//! COM preview handler: stream loading, window ownership, painting, and lifecycle.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use glam::Vec2;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateSolidBrush, DeleteDC, DeleteObject, EndPaint,
    FillRect, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
    SRCCOPY, SelectObject,
};
use windows::Win32::System::Com::{IClassFactory, IStream};
use windows::Win32::System::Ole::{IObjectWithSite, IOleWindow};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::{IInitializeWithItem, IPreviewHandler};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GWLP_USERDATA, MoveWindow, SetWindowLongPtrW, WINDOW_EX_STYLE,
    WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
};
use windows::core::{Error, HRESULT, IUnknown, Weak, implement, w};

#[cfg(feature = "diagnostic-logs")]
use occluview_render::AdapterResult;
use occluview_render::ThumbnailSpec;
use occluview_thumbnail::render_thumb::{
    DEFAULT_THUMBNAIL_TIMEOUT, placeholder_for_oversize_input,
};
use occluview_thumbnail::stream_read::StreamRead;

use super::theme::preview_theme;
use super::window::{PREVIEW_WINDOW_CLASS_NAME, ensure_preview_window_class};
use crate::ShellError;
use crate::com::dib::pixels_to_hbitmap;
use crate::com::module::own_pinned_dll_module;
use crate::com::{ACTIVE_COM_OBJECTS, MAX_OFFSCREEN_EDGE, e_fail, path_extension, stream};
use crate::deferred_source::DeferredSource;
use crate::preview_canvas::center_square_on_canvas;
use crate::preview_scene::PreviewSceneState;
#[cfg(feature = "diagnostic-logs")]
use crate::shell_diagnostics::{
    Adapter, Component, Outcome, Stage, elapsed_ms_since, prepare_writer, record_event,
    record_shell_error,
};

mod interfaces;

#[cfg(feature = "diagnostic-logs")]
const fn diagnostic_adapter(result: AdapterResult) -> Adapter {
    match result {
        AdapterResult::Hardware => Adapter::Hardware,
        AdapterResult::Fallback => Adapter::Fallback,
    }
}

fn source_changed_error() -> ShellError {
    ShellError::Platform("preview source changed while loading".to_string())
}

fn read_preview_stream(stream: &IStream) -> Result<StreamRead, ShellError> {
    let deadline = Instant::now()
        .checked_add(DEFAULT_THUMBNAIL_TIMEOUT)
        .unwrap_or_else(Instant::now);
    read_preview_stream_until(stream, deadline)
}

fn read_preview_stream_until(
    stream: &IStream,
    deadline: Instant,
) -> Result<StreamRead, ShellError> {
    stream::rewind(stream)
        .map_err(|_| ShellError::Platform("rewinding preview stream failed".to_string()))?;
    stream::read_until(stream, deadline)
        .map_err(|_| ShellError::Platform("reading preview stream failed".to_string()))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PreviewDragMode {
    #[default]
    None,
    Orbit,
    Pan,
}

/// Explorer Preview Pane handler; keeps a GPU-prepared scene resident across paints.
#[implement(
    IPreviewHandler,
    IOleWindow,
    IObjectWithSite,
    IInitializeWithFile,
    IInitializeWithItem,
    IInitializeWithStream,
    IClassFactory,
    Agile = false
)]
pub struct PreviewHandler {
    pub(super) owner: RefCell<Weak<IPreviewHandler>>,
    pub(super) source: RefCell<DeferredSource<IStream>>,
    oversize_stream_len: Cell<Option<usize>>,
    parent_hwnd: Cell<HWND>,
    pub(super) preview_hwnd: Cell<HWND>,
    pub(super) preview_bitmap: RefCell<Option<HBITMAP>>,
    pub(super) preview_scene: RefCell<Option<PreviewSceneState>>,
    rect: RefCell<RECT>,
    site: RefCell<Option<Rc<IUnknown>>>,
    site_generation: Cell<u64>,
    pub(super) drag_mode: Cell<PreviewDragMode>,
    last_pointer: Cell<POINT>,
    pub(super) drag_moved: Cell<bool>,
}

impl PreviewHandler {
    /// Create a handler with no staged source; counts toward `DllCanUnloadNow` until dropped.
    pub(in crate::com) fn new() -> Self {
        ACTIVE_COM_OBJECTS.fetch_add(1, Ordering::AcqRel);
        Self {
            owner: RefCell::new(Weak::new()),
            source: RefCell::new(DeferredSource::default()),
            oversize_stream_len: Cell::new(None),
            parent_hwnd: Cell::new(HWND::default()),
            preview_hwnd: Cell::new(HWND::default()),
            preview_bitmap: RefCell::new(None),
            preview_scene: RefCell::new(None),
            rect: RefCell::new(RECT::default()),
            site: RefCell::new(None),
            site_generation: Cell::new(0),
            drag_mode: Cell::new(PreviewDragMode::None),
            last_pointer: Cell::new(POINT::default()),
            drag_moved: Cell::new(false),
        }
    }

    fn initialize_path(&self, path: PathBuf) {
        let retired = self
            .source
            .borrow_mut()
            .initialize_path(path.clone(), path_extension(&path));
        self.oversize_stream_len.set(None);
        self.preview_scene.borrow_mut().take();
        self.clear_preview_bitmap();
        self.reset_drag();
        drop(retired);
    }

    fn preview_size(&self) -> (u32, u32) {
        let rect = *self.rect.borrow();
        (
            rect.right.abs_diff(rect.left).clamp(1, i32::MAX as u32),
            rect.bottom.abs_diff(rect.top).clamp(1, i32::MAX as u32),
        )
    }

    fn preview_size_u16(&self) -> [u16; 2] {
        let (width, height) = self.preview_size();
        [
            width.min(MAX_OFFSCREEN_EDGE) as u16,
            height.min(MAX_OFFSCREEN_EDGE) as u16,
        ]
    }

    fn render_to_hbitmap(&self, width: u32, height: u32) -> windows::core::Result<HBITMAP> {
        let activation = self.source.borrow().token();
        let width = width.clamp(1, MAX_OFFSCREEN_EDGE);
        let height = height.clamp(1, MAX_OFFSCREEN_EDGE);
        let theme = preview_theme();
        let pixels = match self.render_preview_pixels(
            [width as u16, height as u16],
            theme.background_srgb(),
            theme.canvas_rgba(),
        ) {
            Ok(pixels) => {
                if !self.source.borrow().is_current(activation) {
                    tracing::warn!(
                        "preview render completed after a newer activation; returning failure"
                    );
                    return Err(e_fail());
                }
                pixels
            }
            Err(error) => {
                if !self.source.borrow().is_current(activation) {
                    tracing::warn!(
                        ?error,
                        "preview render failed after a newer activation; returning failure"
                    );
                    return Err(e_fail());
                }
                tracing::warn!(?error, "preview render failed; returning placeholder");
                self.preview_scene.borrow_mut().take();
                centered_preview_placeholder(width, height, theme.canvas_rgba(), |spec| {
                    occluview_thumbnail::placeholder::placeholder_thumbnail(spec)
                })
            }
        };
        pixels_to_hbitmap(&pixels, width, height)
    }

    fn render_preview_pixels(
        &self,
        size_px: [u16; 2],
        background_srgb: [f64; 4],
        canvas_rgba: [u8; 4],
    ) -> Result<Vec<u8>, ShellError> {
        if let Some(byte_len) = self.oversize_stream_len.get() {
            return Ok(oversize_preview_placeholder(
                u32::from(size_px[0]),
                u32::from(size_px[1]),
                byte_len,
                canvas_rgba,
            ));
        }

        #[cfg(feature = "diagnostic-logs")]
        let (scene_was_loaded, started) = {
            prepare_writer();
            (self.preview_scene.borrow().is_some(), Instant::now())
        };
        let load_result = self.ensure_preview_scene_loaded();
        #[cfg(feature = "diagnostic-logs")]
        if !scene_was_loaded {
            match &load_result {
                Ok(()) => {
                    if let Some(state) = self.preview_scene.borrow().as_ref() {
                        let adapter = diagnostic_adapter(state.adapter_result());
                        for stage in [Stage::SceneLoad, Stage::Adapter] {
                            record_event(
                                Component::Preview,
                                stage,
                                Outcome::Completed,
                                adapter,
                                elapsed_ms_since(started),
                            );
                        }
                    }
                }
                Err(error) => record_shell_error(
                    error,
                    Component::Preview,
                    Stage::SceneLoad,
                    Adapter::NotObserved,
                    elapsed_ms_since(started),
                ),
            }
        }
        load_result?;
        if let Some(byte_len) = self.oversize_stream_len.get() {
            return Ok(oversize_preview_placeholder(
                u32::from(size_px[0]),
                u32::from(size_px[1]),
                byte_len,
                canvas_rgba,
            ));
        }
        let preview = self.preview_scene.borrow();
        let state = preview
            .as_ref()
            .ok_or_else(|| ShellError::Platform("preview scene unavailable".to_string()))?;
        let rendered = state.render_rgba_with_background(size_px, background_srgb);
        #[cfg(feature = "diagnostic-logs")]
        if let Err(error) = &rendered {
            record_shell_error(
                error,
                Component::Preview,
                Stage::Render,
                diagnostic_adapter(state.adapter_result()),
                elapsed_ms_since(started),
            );
        }
        rendered
    }

    fn ensure_preview_scene_loaded(&self) -> Result<(), ShellError> {
        if self.preview_scene.borrow().is_some() || self.oversize_stream_len.get().is_some() {
            return Ok(());
        }

        let mut activation = self.source.borrow().token();
        let source_path = self.source.borrow().path().map(PathBuf::from);
        let pending = self.source.borrow_mut().take_pending_stream();
        let mut scene_state = None;
        let mut oversize = None;

        if let Some(path) = source_path {
            let state_result = PreviewSceneState::from_file(&path);
            if !self.source.borrow().is_current(activation) {
                return Err(source_changed_error());
            }
            scene_state = Some(state_result?);
        } else if let Some((stream, extension, taken_activation)) = pending {
            activation = taken_activation;
            let read_result = read_preview_stream(&stream);
            if !self.source.borrow().is_current(activation) {
                return Err(source_changed_error());
            }
            let read = match read_result {
                Ok(read) => read,
                Err(error) => {
                    let released = self
                        .source
                        .borrow_mut()
                        .restore_pending_stream(stream, activation);
                    drop(released);
                    return Err(error);
                }
            };
            match read {
                StreamRead::Complete(bytes) => {
                    let state_result = PreviewSceneState::from_bytes(extension.as_deref(), &bytes);
                    if !self.source.borrow().is_current(activation) {
                        return Err(source_changed_error());
                    }
                    // The renderer may only be busy or lost: keep the stream for a retry.
                    let (loaded, released) = self.source.borrow_mut().keep_unless_loaded(
                        stream,
                        activation,
                        state_result,
                    );
                    drop(released);
                    scene_state = Some(loaded?);
                }
                StreamRead::OverCap { byte_len } => {
                    oversize = Some(byte_len);
                }
                StreamRead::ReadFailed | StreamRead::TimedOut => {
                    let released = self
                        .source
                        .borrow_mut()
                        .restore_pending_stream(stream, activation);
                    drop(released);
                    return Err(ShellError::Platform(
                        "reading preview stream failed".to_string(),
                    ));
                }
            }
        } else {
            return Err(ShellError::Platform(
                "preview handler has no file or stream source".to_string(),
            ));
        }

        if !self.source.borrow().is_current(activation) {
            return Err(source_changed_error());
        }
        if let Some(byte_len) = oversize {
            self.oversize_stream_len.set(Some(byte_len));
            return Ok(());
        }
        let Some(state) = scene_state else {
            return Err(ShellError::Platform(
                "preview handler has no loaded source".to_string(),
            ));
        };
        *self.preview_scene.borrow_mut() = Some(state);
        Ok(())
    }

    pub(super) fn render_preview_now(&self) -> windows::core::Result<()> {
        let hwnd = self.preview_hwnd.get();
        if hwnd.0.is_null() {
            return Err(e_fail());
        }
        let (width, height) = self.preview_size();
        let hbmp = self.render_to_hbitmap(width, height)?;
        self.replace_preview_bitmap(hbmp);
        // SAFETY: `hwnd` is the live preview child window owned by this object.
        if unsafe { RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_UPDATENOW) }.0 == 0 {
            return Err(e_fail());
        }
        Ok(())
    }

    fn replace_preview_bitmap(&self, hbmp: HBITMAP) {
        if let Some(previous) = self.preview_bitmap.borrow_mut().replace(hbmp) {
            // Best-effort Win32 bitmap handle close for the replaced bitmap.
            // SAFETY: the previous bitmap was allocated by this module.
            drop(unsafe { DeleteObject(HGDIOBJ(previous.0)) }.ok());
        }
    }

    fn clear_preview_bitmap(&self) {
        if let Some(previous) = self.preview_bitmap.borrow_mut().take() {
            // Best-effort Win32 bitmap handle close for the preview bitmap.
            // SAFETY: the bitmap was allocated by this module.
            drop(unsafe { DeleteObject(HGDIOBJ(previous.0)) }.ok());
        }
    }

    fn ensure_preview_window(&self) -> windows::core::Result<HWND> {
        let hwnd = self.preview_hwnd.get();
        if !hwnd.0.is_null() {
            return Ok(hwnd);
        }
        let parent = self.parent_hwnd.get();
        if parent.0.is_null() {
            return Err(e_fail());
        }
        ensure_preview_window_class()?;
        let rect = *self.rect.borrow();
        let (width, height) = self.preview_size();
        let style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS;
        let create_param = std::ptr::from_ref::<Self>(self) as *const std::ffi::c_void;
        let module = own_pinned_dll_module().map_err(|_| e_fail())?;
        // SAFETY: Explorer supplied `parent` via IPreviewHandler::SetWindow.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PREVIEW_WINDOW_CLASS_NAME,
                w!(""),
                style,
                rect.left,
                rect.top,
                width as i32,
                height as i32,
                Some(parent),
                None,
                Some(HINSTANCE(module.0)),
                Some(create_param),
            )
        }?;
        self.preview_hwnd.set(hwnd);
        Ok(hwnd)
    }

    fn resize_preview_window(&self) -> windows::core::Result<()> {
        let hwnd = self.preview_hwnd.get();
        if hwnd.0.is_null() {
            return Ok(());
        }
        let rect = *self.rect.borrow();
        let (width, height) = self.preview_size();
        // SAFETY: `hwnd` is a child window created by this object.
        unsafe { MoveWindow(hwnd, rect.left, rect.top, width as i32, height as i32, true) }?;
        Ok(())
    }

    pub(super) fn destroy_preview_window(&self) {
        let hwnd = self.preview_hwnd.replace(HWND::default());
        if !hwnd.0.is_null() {
            // SAFETY: `hwnd` is this object's child window; clear `GWLP_USERDATA` so it cannot
            // hold a dangling pointer.
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            // Best-effort Win32 window cleanup for the owned preview child.
            // SAFETY: `hwnd` is a child window created by this object.
            drop(unsafe { DestroyWindow(hwnd) });
        }
        self.clear_preview_bitmap();
    }

    fn clear_loaded_content(&self) {
        let retired = self.source.borrow_mut().clear_all();
        self.oversize_stream_len.set(None);
        self.preview_scene.borrow_mut().take();
        self.clear_preview_bitmap();
        self.reset_drag();
        drop(retired);
    }

    fn reset_drag(&self) {
        self.drag_mode.set(PreviewDragMode::None);
        self.drag_moved.set(false);
    }

    pub(super) fn begin_drag(&self, mode: PreviewDragMode, pointer: POINT) {
        self.drag_mode.set(mode);
        self.last_pointer.set(pointer);
        self.drag_moved.set(false);
    }

    pub(super) fn update_drag(&self, pointer: POINT) -> windows::core::Result<()> {
        let previous = self.last_pointer.replace(pointer);
        let delta = Vec2::new(
            (pointer.x - previous.x) as f32,
            (pointer.y - previous.y) as f32,
        );
        if delta.length_squared() <= f32::EPSILON {
            return Ok(());
        }
        self.drag_moved.set(true);
        self.ensure_preview_scene_loaded()
            .map_err(shell_error_to_hresult)?;
        let size_px = self.preview_size_u16();
        let changed = {
            let mut preview = self.preview_scene.borrow_mut();
            let Some(state) = preview.as_mut() else {
                return Ok(());
            };
            match self.drag_mode.get() {
                PreviewDragMode::Orbit => state.orbit_drag_delta(delta, size_px),
                PreviewDragMode::Pan => state.pan_drag(delta, size_px),
                PreviewDragMode::None => false,
            }
        };
        if changed {
            self.render_preview_now()?;
        }
        Ok(())
    }

    pub(super) fn end_drag(&self) {
        self.drag_mode.set(PreviewDragMode::None);
    }

    pub(super) fn apply_scene_change(
        &self,
        change: impl FnOnce(&mut PreviewSceneState) -> bool,
    ) -> windows::core::Result<()> {
        self.ensure_preview_scene_loaded()
            .map_err(shell_error_to_hresult)?;
        let changed = {
            let mut preview = self.preview_scene.borrow_mut();
            preview.as_mut().is_some_and(change)
        };
        if changed {
            self.render_preview_now()?;
        }
        Ok(())
    }

    pub(super) fn zoom_preview(&self, scroll_y: f32) -> windows::core::Result<()> {
        self.apply_scene_change(|state| state.zoom_scroll(scroll_y))
    }

    pub(super) fn focus_preview_point(&self, pointer: POINT) -> windows::core::Result<()> {
        self.apply_scene_change(|state| {
            state.focus_pointer(
                Vec2::new(pointer.x as f32, pointer.y as f32),
                self.preview_size_u16(),
            )
        })
    }

    pub(super) fn paint_preview(&self, hwnd: HWND) {
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: `hwnd` is this object's preview child window and `paint` is valid.
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        let (width, height) = self.preview_size();
        let mut covered = (0_u32, 0_u32);
        if let Some(bitmap) = *self.preview_bitmap.borrow() {
            // SAFETY: `hdc` is valid for the active paint cycle.
            let memory_dc = unsafe { CreateCompatibleDC(Some(hdc)) };
            if !memory_dc.0.is_null() {
                // SAFETY: the bitmap handle is owned by this module.
                let previous = unsafe { SelectObject(memory_dc, HGDIOBJ(bitmap.0)) };
                let blit_width = width.min(MAX_OFFSCREEN_EDGE);
                let blit_height = height.min(MAX_OFFSCREEN_EDGE);
                // Best-effort Win32 paint blit, a failed blit is ignored in this cycle.
                // SAFETY: both DCs are valid for this paint cycle.
                drop(unsafe {
                    BitBlt(
                        hdc,
                        0,
                        0,
                        blit_width as i32,
                        blit_height as i32,
                        Some(memory_dc),
                        0,
                        0,
                        SRCCOPY,
                    )
                });
                covered = (blit_width, blit_height);
                // Best-effort Win32 GDI cleanup restoring the previous bitmap object.
                // SAFETY: restore the previous selected object before deleting the DC.
                let _ = unsafe { SelectObject(memory_dc, previous) };
                // Best-effort Win32 GDI handle close for the temporary memory DC.
                // SAFETY: the temporary memory DC was created above.
                drop(unsafe { DeleteDC(memory_dc) }.ok());
            }
        }
        paint_uncovered_preview(hdc, width, height, covered);
        // Best-effort Win32 cleanup completing the paint cycle.
        // SAFETY: completes the paint cycle begun with BeginPaint above.
        drop(unsafe { EndPaint(hwnd, &paint) }.ok());
    }
}

fn paint_uncovered_preview(hdc: HDC, width: u32, height: u32, covered: (u32, u32)) {
    let rects = uncovered_preview_rects(width, height, covered.0, covered.1);
    if rects.is_empty() {
        return;
    }
    let [red, green, blue, _] = preview_theme().canvas_rgba();
    let color = COLORREF(u32::from(red) | (u32::from(green) << 8) | (u32::from(blue) << 16));
    // SAFETY: creates a brush owned by this function, deleted below.
    let brush = unsafe { CreateSolidBrush(color) };
    if brush.0.is_null() {
        return;
    }
    for rect in rects {
        // Best-effort Win32 paint fill, a failed fill is ignored in this cycle.
        // SAFETY: `hdc` is valid and `rect` is a client-relative rectangle.
        let _ = unsafe { FillRect(hdc, &rect, brush) };
    }
    // Best-effort Win32 GDI handle close for the temporary brush.
    // SAFETY: `brush` was created above and the fills are done.
    drop(unsafe { DeleteObject(HGDIOBJ(brush.0)) }.ok());
}

fn uncovered_preview_rects(
    width: u32,
    height: u32,
    covered_width: u32,
    covered_height: u32,
) -> Vec<RECT> {
    let mut rects = Vec::new();
    if covered_width < width {
        rects.push(RECT {
            left: covered_width as i32,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        });
    }
    if covered_height < height {
        rects.push(RECT {
            left: 0,
            top: covered_height as i32,
            right: covered_width.min(width) as i32,
            bottom: height as i32,
        });
    }
    rects
}

fn centered_preview_placeholder(
    width: u32,
    height: u32,
    canvas_rgba: [u8; 4],
    square: impl FnOnce(ThumbnailSpec) -> Vec<u8>,
) -> Vec<u8> {
    let edge_px = width.min(height).clamp(1, MAX_OFFSCREEN_EDGE) as u16;
    let spec = ThumbnailSpec {
        size_px: edge_px,
        background: [0.0, 0.0, 0.0, 0.0],
    };
    center_square_on_canvas(&square(spec), edge_px, width, height, canvas_rgba)
}

fn oversize_preview_placeholder(
    width: u32,
    height: u32,
    byte_len: usize,
    canvas_rgba: [u8; 4],
) -> Vec<u8> {
    centered_preview_placeholder(width, height, canvas_rgba, |spec| {
        placeholder_for_oversize_input(spec, byte_len)
    })
}

impl Default for PreviewHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PreviewHandler {
    fn drop(&mut self) {
        self.destroy_preview_window();
        ACTIVE_COM_OBJECTS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn shell_error_to_hresult(error: ShellError) -> Error {
    Error::new(HRESULT(0x8000_4005_u32 as i32), format!("{error}"))
}

#[cfg(test)]
mod tests;
