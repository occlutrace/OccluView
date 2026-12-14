use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;
#[cfg(feature = "diagnostic-logs")]
use std::time::Instant;

use glam::Vec2;
use windows::core::{implement, w, HRESULT, IUnknown};
use windows::Win32::Foundation::{HINSTANCE, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, DeleteDC, DeleteObject, EndPaint, HGDIOBJ, HBITMAP,
    PAINTSTRUCT, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow, SRCCOPY, SelectObject,
};
use windows::Win32::System::Com::{IClassFactory, IStream};
use windows::Win32::System::Ole::{IObjectWithSite, IOleWindow};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::{IInitializeWithItem, IPreviewHandler};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GWLP_USERDATA, MoveWindow, WINDOW_EX_STYLE, WS_CHILD,
    WS_CLIPSIBLINGS, WS_VISIBLE,
};

#[cfg(feature = "diagnostic-logs")]
use occluview_render::AdapterResult;
use occluview_render::ThumbnailSpec;
use occluview_thumbnail::render_thumb::placeholder_for_oversize_input;
use occluview_thumbnail::stream_read::StreamRead;

use crate::com::dib::pixels_to_hbitmap;
use crate::com::module::own_pinned_dll_module;
use crate::com::{
    ACTIVE_COM_OBJECTS, MAX_OFFSCREEN_EDGE, PREVIEW_WINDOW_CLASS_NAME, e_fail, path_extension,
    stream,
};
use crate::deferred_source::DeferredSource;
use crate::preview_canvas::center_square_on_canvas;
use crate::preview_scene::PreviewSceneState;
use crate::ShellError;
#[cfg(feature = "diagnostic-logs")]
use crate::shell_diagnostics::{
    elapsed_ms_since, prepare_shell_diagnostics, record_event, record_shell_error,
    ShellDiagnosticAdapter, ShellDiagnosticComponent, ShellDiagnosticOutcome, ShellDiagnosticStage,
};
use super::theme::preview_theme;
use super::window::ensure_preview_window_class;

mod interfaces;

#[cfg(feature = "diagnostic-logs")]
const fn diagnostic_adapter(result: AdapterResult) -> ShellDiagnosticAdapter {
    match result {
        AdapterResult::Hardware => ShellDiagnosticAdapter::Hardware,
        AdapterResult::Fallback => ShellDiagnosticAdapter::Fallback,
    }
}

fn source_changed_error() -> ShellError {
    ShellError::Platform("preview source changed while loading".to_string())
}

fn read_preview_stream(stream: &IStream) -> Result<StreamRead, ShellError> {
    stream::rewind(stream)
        .map_err(|_| ShellError::Platform("rewinding preview stream failed".to_string()))?;
    stream::read(stream)
        .map_err(|_| ShellError::Platform("reading preview stream failed".to_string()))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PreviewDragMode {
    #[default]
    None,
    Orbit,
    Pan,
}

/// Explorer Preview Pane handler. Keeps a GPU-prepared scene resident so
/// resizes and pointer input re-render without reparsing. Cells make it `!Sync`.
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
    pub(super) owner: std::cell::RefCell<windows::core::Weak<IPreviewHandler>>,
    pub(super) source: std::cell::RefCell<DeferredSource<IStream>>,
    oversize_stream_len: std::cell::Cell<Option<usize>>,
    parent_hwnd: std::cell::Cell<HWND>,
    pub(super) preview_hwnd: std::cell::Cell<HWND>,
    pub(super) preview_bitmap: std::cell::RefCell<Option<HBITMAP>>,
    pub(super) preview_scene: std::cell::RefCell<Option<PreviewSceneState>>,
    rect: std::cell::RefCell<RECT>,
    site: std::cell::RefCell<Option<Rc<IUnknown>>>,
    site_generation: std::cell::Cell<u64>,
    pub(super) drag_mode: std::cell::Cell<PreviewDragMode>,
    last_pointer: std::cell::Cell<POINT>,
    pub(super) drag_moved: std::cell::Cell<bool>,
}

impl PreviewHandler {
    /// Create a handler with no staged source.
    ///
    /// The object counts toward `DllCanUnloadNow` until it is dropped.
    pub fn new() -> Self {
        ACTIVE_COM_OBJECTS.fetch_add(1, Ordering::AcqRel);
        Self {
            owner: std::cell::RefCell::new(windows::core::Weak::new()),
            source: std::cell::RefCell::new(DeferredSource::default()),
            oversize_stream_len: std::cell::Cell::new(None),
            parent_hwnd: std::cell::Cell::new(HWND::default()),
            preview_hwnd: std::cell::Cell::new(HWND::default()),
            preview_bitmap: std::cell::RefCell::new(None),
            preview_scene: std::cell::RefCell::new(None),
            rect: std::cell::RefCell::new(RECT::default()),
            site: std::cell::RefCell::new(None),
            site_generation: std::cell::Cell::new(0),
            drag_mode: std::cell::Cell::new(PreviewDragMode::None),
            last_pointer: std::cell::Cell::new(POINT::default()),
            drag_moved: std::cell::Cell::new(false),
        }
    }

    fn initialize_path(&self, path: PathBuf) {
        let retired = self
            .source
            .borrow_mut()
            .initialize_path(path.clone(), path_extension(&path));
        self.oversize_stream_len.set(None);
        self.preview_scene.borrow_mut().take();
        drop(retired);
    }

    /// Size of the pane from the last `SetRect`, clamped so a frame can be drawn.
    fn preview_size(&self) -> (u32, u32) {
        let rect = *self.rect.borrow();
        (
            (rect.right - rect.left).unsigned_abs().max(1),
            (rect.bottom - rect.top).unsigned_abs().max(1),
        )
    }

    fn preview_size_u16(&self) -> [u16; 2] {
        let (width, height) = self.preview_size();
        [
            width.clamp(1, u32::from(u16::MAX)) as u16,
            height.clamp(1, u32::from(u16::MAX)) as u16,
        ]
    }

    /// Render the current scene at `width` x `height`, each edge clamped to
    /// `MAX_OFFSCREEN_EDGE`; a render failure returns a placeholder instead.
    fn render_to_hbitmap(&self, width: u32, height: u32) -> windows::core::Result<HBITMAP> {
        // Capture activation first: a reentrant stream call can supersede it.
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
                if let Some(byte_len) = self.oversize_stream_len.get() {
                    oversize_preview_placeholder(width, height, byte_len, theme.canvas_rgba())
                } else {
                    let preview_edge_px = width.min(height).clamp(1, MAX_OFFSCREEN_EDGE) as u16;
                    let spec = ThumbnailSpec {
                        size_px: preview_edge_px,
                        background: [0.0, 0.0, 0.0, 0.0],
                    };
                    let square = occluview_thumbnail::placeholder::placeholder_thumbnail(spec);
                    center_square_on_canvas(
                        &square,
                        preview_edge_px,
                        width,
                        height,
                        theme.canvas_rgba(),
                    )
                }
            }
        };
        pixels_to_hbitmap(&pixels, width, height)
    }

    /// Pixels of one frame over `background_srgb`; an over-cap stream yields
    /// its placeholder instead of a scene.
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
            prepare_shell_diagnostics();
            (self.preview_scene.borrow().is_some(), Instant::now())
        };
        let load_result = self.ensure_preview_scene_loaded();
        #[cfg(feature = "diagnostic-logs")]
        if !scene_was_loaded {
            match &load_result {
                Ok(()) => {
                    if let Some(state) = self.preview_scene.borrow().as_ref() {
                        let adapter = diagnostic_adapter(state.adapter_result());
                        for stage in [
                            ShellDiagnosticStage::SceneLoad,
                            ShellDiagnosticStage::Adapter,
                        ] {
                            record_event(
                                ShellDiagnosticComponent::Preview,
                                stage,
                                ShellDiagnosticOutcome::Completed,
                                adapter,
                                elapsed_ms_since(started),
                            );
                        }
                    }
                }
                Err(error) => record_shell_error(
                    error,
                    ShellDiagnosticComponent::Preview,
                    ShellDiagnosticStage::SceneLoad,
                    ShellDiagnosticAdapter::NotObserved,
                    elapsed_ms_since(started),
                ),
            }
        }
        load_result?;
        let preview = self.preview_scene.borrow();
        let state = preview
            .as_ref()
            .ok_or_else(|| ShellError::Platform("preview scene unavailable".to_string()))?;
        let rendered = state.render_rgba_with_background(size_px, background_srgb);
        #[cfg(feature = "diagnostic-logs")]
        if let Err(error) = &rendered {
            record_shell_error(
                error,
                ShellDiagnosticComponent::Preview,
                ShellDiagnosticStage::Render,
                diagnostic_adapter(state.adapter_result()),
                elapsed_ms_since(started),
            );
        }
        rendered
    }

    /// Load the path or staged stream once and install the scene.
    ///
    /// An over-cap stream records its length instead of a scene. A result is
    /// installed only while its activation token is current.
    pub(super) fn ensure_preview_scene_loaded(&self) -> Result<(), ShellError> {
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
            match read_result? {
                StreamRead::Complete(bytes) => {
                    let state_result = PreviewSceneState::from_bytes(extension.as_deref(), &bytes);
                    if !self.source.borrow().is_current(activation) {
                        return Err(source_changed_error());
                    }
                    scene_state = Some(state_result?);
                }
                StreamRead::OverCap { byte_len } => {
                    oversize = Some(byte_len);
                }
                StreamRead::ReadFailed | StreamRead::TimedOut => {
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

        // Fence again before installing a late result; Release can reenter.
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

    /// Render at the current pane size and repaint the preview window.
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
            // SAFETY: the previous bitmap was allocated by this module.
            let _ = unsafe { DeleteObject(HGDIOBJ(previous.0)) };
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
            // Clear `GWLP_USERDATA` so a surviving window cannot hold a dangling pointer.
            // SAFETY: `hwnd` is a child window created by this object.
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0)
            };
            // SAFETY: `hwnd` is a child window created by this object.
            let _ = unsafe { DestroyWindow(hwnd) };
        }
        if let Some(previous) = self.preview_bitmap.borrow_mut().take() {
            // SAFETY: the bitmap was allocated by this module.
            let _ = unsafe { DeleteObject(HGDIOBJ(previous.0)) };
        }
    }

    fn clear_loaded_content(&self) {
        let retired = self.source.borrow_mut().clear_all();
        self.oversize_stream_len.set(None);
        self.preview_scene.borrow_mut().take();
        self.drag_mode.set(PreviewDragMode::None);
        self.drag_moved.set(false);
        drop(retired);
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
                PreviewDragMode::Orbit => {
                    // Raw motion maps to the shared camera; presentation corrects vertical.
                    state.orbit_drag_delta(delta, size_px)
                }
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

    pub(super) fn zoom_preview(&self, scroll_y: f32) -> windows::core::Result<()> {
        self.ensure_preview_scene_loaded()
            .map_err(shell_error_to_hresult)?;
        let changed = {
            let mut preview = self.preview_scene.borrow_mut();
            preview
                .as_mut()
                .is_some_and(|state| state.zoom_scroll(scroll_y))
        };
        if changed {
            self.render_preview_now()?;
        }
        Ok(())
    }

    pub(super) fn focus_preview_point(&self, pointer: POINT) -> windows::core::Result<()> {
        self.ensure_preview_scene_loaded()
            .map_err(shell_error_to_hresult)?;
        let changed = {
            let mut preview = self.preview_scene.borrow_mut();
            preview.as_mut().is_some_and(|state| {
                state.focus_pointer(
                    Vec2::new(pointer.x as f32, pointer.y as f32),
                    self.preview_size_u16(),
                )
            })
        };
        if changed {
            self.render_preview_now()?;
        }
        Ok(())
    }

    /// Blit the cached bitmap into `hwnd`'s paint cycle.
    pub(super) fn paint_preview(&self, hwnd: HWND) {
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: `hwnd` is this object's preview child window and `paint` is valid.
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        if let Some(bitmap) = *self.preview_bitmap.borrow() {
            // SAFETY: `hdc` is valid for the active paint cycle.
            let memory_dc = unsafe { CreateCompatibleDC(Some(hdc)) };
            if !memory_dc.0.is_null() {
                // SAFETY: the bitmap handle is owned by this module.
                let previous = unsafe { SelectObject(memory_dc, HGDIOBJ(bitmap.0)) };
                // Blit only the bitmap extent; a larger pane would read past it.
                let (width, height) = self.preview_size();
                let blit_width = width.min(MAX_OFFSCREEN_EDGE);
                let blit_height = height.min(MAX_OFFSCREEN_EDGE);
                // SAFETY: both DCs are valid for this paint cycle.
                let _ = unsafe {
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
                };
                // SAFETY: restore the previous selected object before deleting the DC.
                let _ = unsafe { SelectObject(memory_dc, previous) };
                // SAFETY: the temporary memory DC was created above.
                let _ = unsafe { DeleteDC(memory_dc) };
            }
        }
        // SAFETY: completes the paint cycle begun with BeginPaint above.
        let _ = unsafe { EndPaint(hwnd, &paint) };
    }
}

fn oversize_preview_placeholder(
    width: u32,
    height: u32,
    byte_len: usize,
    canvas_rgba: [u8; 4],
) -> Vec<u8> {
    let edge_px = width.min(height).clamp(1, MAX_OFFSCREEN_EDGE) as u16;
    let spec = ThumbnailSpec {
        size_px: edge_px,
        background: [0.0, 0.0, 0.0, 0.0],
    };
    let square = placeholder_for_oversize_input(spec, byte_len);
    center_square_on_canvas(&square, edge_px, width, height, canvas_rgba)
}

impl Default for PreviewHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PreviewHandler {
    fn drop(&mut self) {
        // Unload can be skipped, so Drop must detach the window and free the bitmap.
        self.destroy_preview_window();
        ACTIVE_COM_OBJECTS.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(super) fn shell_error_to_hresult(error: ShellError) -> windows::core::Error {
    windows::core::Error::new(HRESULT(0x8000_4005_u32 as i32), format!("{error}"))
}

#[cfg(test)]
mod tests;
