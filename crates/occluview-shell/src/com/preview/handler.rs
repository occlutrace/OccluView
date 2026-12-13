use super::super::{
    center_square_on_canvas, com_entry, e_fail, e_notimpl, e_pointer, implement,
    own_pinned_dll_module, path_extension, placeholder_for_oversize_input,
    s_false, w, BeginPaint, BitBlt, CoTaskMemFree, CreateCompatibleDC, CreateWindowExW,
    DeferredSource, DeleteDC, DeleteObject, DestroyWindow, EndPaint, GetKeyboardFocus,
    IClassFactory, IInitializeWithFile, IInitializeWithFile_Impl, IInitializeWithItem,
    IInitializeWithItem_Impl, IInitializeWithStream, IInitializeWithStream_Impl, IObjectWithSite,
    IObjectWithSite_Impl, IOleWindow, IOleWindow_Impl, IPreviewHandler, IPreviewHandler_Impl,
    IShellItem, IStream, IUnknown, Interface, MoveWindow, Ordering, PathBuf, PreviewSceneState,
    RedrawWindow, Ref, SelectObject, SetKeyboardFocus, SetParent, ShellError, StreamRead,
    ThumbnailSpec, Vec2, ACTIVE_COM_OBJECTS, BOOL, GUID, GWLP_USERDATA, HBITMAP,
    HGDIOBJ, HINSTANCE, HRESULT, HWND, MAX_OFFSCREEN_EDGE, MSG, PAINTSTRUCT, PCWSTR, POINT,
    PREVIEW_WINDOW_CLASS_NAME, RDW_INVALIDATE, RDW_UPDATENOW, RECT, SIGDN_FILESYSPATH, SRCCOPY,
    WINDOW_EX_STYLE, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
};

#[path = "interfaces.rs"]
mod interfaces;

use super::super::dib::pixels_to_hbitmap;
use super::super::stream;
#[cfg(test)]
use super::super::ThumbnailProvider;
use super::theme::preview_theme;
use super::window::ensure_preview_window_class;

#[cfg(feature = "diagnostic-logs")]
use crate::shell_diagnostics::{
    elapsed_ms_since, prepare_shell_diagnostics, record_event, record_shell_error,
    ShellDiagnosticAdapter, Component, ShellDiagnosticOutcome, ShellDiagnosticStage,
};
#[cfg(feature = "diagnostic-logs")]
use occluview_render::AdapterResult;
use std::os::windows::ffi::OsStringExt;
use std::rc::Rc;
#[cfg(feature = "diagnostic-logs")]
use std::time::Instant;
use windows::core::IUnknownImpl;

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

/// Rewind and read the preview stream synchronously, with no handler
/// borrow held.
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

/// Explorer Preview Pane handler.
///
/// Unlike thumbnails, the preview path keeps a GPU-prepared scene resident
/// after the first load. That allows resizes and pointer interaction to
/// re-render the same file without reparsing or re-uploading the mesh payload.
// Fields are `RefCell`/`Cell`, so the class is `!Sync` and must not advertise
// a free-threaded marshaler; its state and window are apartment-affine.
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
    // An `Rc` snapshot lets a site query run without holding the RefCell
    // across a reentrant `QueryInterface`, while keeping the COM reference
    // alive until the last snapshot is dropped.
    site: std::cell::RefCell<Option<Rc<IUnknown>>>,
    site_generation: std::cell::Cell<u64>,
    pub(super) drag_mode: std::cell::Cell<PreviewDragMode>,
    last_pointer: std::cell::Cell<POINT>,
    pub(super) drag_moved: std::cell::Cell<bool>,
}

impl PreviewHandler {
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
        // Drop the retired COM reference only after the source borrow is gone;
        // its Release can reenter Initialize/Unload.
        drop(retired);
    }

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

    fn render_to_hbitmap(&self, width: u32, height: u32) -> windows::core::Result<HBITMAP> {
        // Capture this render's activation first: a reentrant Initialize/Unload
        // inside a custom stream call advances the token, and the superseded
        // render must not cache a placeholder or erase the newer scene.
        let activation = self.source.borrow().token();
        let width = width.clamp(1, MAX_OFFSCREEN_EDGE);
        let height = height.clamp(1, MAX_OFFSCREEN_EDGE);
        let theme = preview_theme();
        let pixels = match self.render_preview_pixels(
            [width as u16, height as u16],
            theme.background_linear(),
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
                // The renderer drops itself after a render error, so clear the scene
                // and let the next paint reload against a fresh device.
                self.preview_scene.borrow_mut().take();
                let preview_edge_px = width.min(height).clamp(1, MAX_OFFSCREEN_EDGE) as u16;
                let spec = ThumbnailSpec {
                    size_px: preview_edge_px,
                    background: [0.0, 0.0, 0.0, 0.0],
                };
                let square = if let Some(byte_len) = self.oversize_stream_len.get() {
                    placeholder_for_oversize_input(spec, byte_len)
                } else {
                    occluview_thumbnail::placeholder::placeholder_thumbnail(spec)
                };
                center_square_on_canvas(
                    &square,
                    preview_edge_px,
                    width,
                    height,
                    theme.canvas_rgba(),
                )
            }
        };
        pixels_to_hbitmap(&pixels, width, height)
    }

    fn render_preview_pixels(
        &self,
        size_px: [u16; 2],
        background_linear: [f64; 4],
        canvas_rgba: [u8; 4],
    ) -> Result<Vec<u8>, ShellError> {
        if let Some(byte_len) = self.oversize_stream_len.get() {
            let preview_edge_px = u32::from(size_px[0]).min(u32::from(size_px[1])) as u16;
            let spec = ThumbnailSpec {
                size_px: preview_edge_px.max(1),
                background: [0.0, 0.0, 0.0, 0.0],
            };
            let square = placeholder_for_oversize_input(spec, byte_len);
            return Ok(center_square_on_canvas(
                &square,
                spec.size_px,
                u32::from(size_px[0]),
                u32::from(size_px[1]),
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
                                Component::Preview,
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
                    Component::Preview,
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
        let rendered = state.render_rgba_with_background(size_px, background_linear);
        #[cfg(feature = "diagnostic-logs")]
        if let Err(error) = &rendered {
            record_shell_error(
                error,
                Component::Preview,
                ShellDiagnosticStage::Render,
                diagnostic_adapter(state.adapter_result()),
                elapsed_ms_since(started),
            );
        }
        rendered
    }

    /// Load the preview input synchronously on the COM apartment. Stream input
    /// has no elapsed-time limit because the owned stream is never borrowed
    /// through the handler.
    pub(super) fn ensure_preview_scene_loaded(&self) -> Result<(), ShellError> {
        if self.preview_scene.borrow().is_some() || self.oversize_stream_len.get().is_some() {
            return Ok(());
        }

        let mut activation = self.source.borrow().token();
        let source_path = self.source.borrow().path().map(PathBuf::from);
        // Borrow ends here. The rest works on owned state so a custom IStream can reenter.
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

        // The owned stream (and its final COM Release) has left scope above.
        // Fence again before installing a late parse result or oversize state; a
        // custom Release can reenter Initialize/Unload.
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
        // SAFETY: `hwnd` is our live preview child window.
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
        // The child window carries the DLL's module identity, as the class registration does.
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
            // Clear `GWLP_USERDATA` unconditionally: `DestroyWindow` only works
            // from the creating thread, and a surviving window must not hold a
            // pointer to memory that is about to be freed. Clearing the slot is
            // legal cross-thread and leaves a plain `DefWindowProcW` shell.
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
        // Drop the retired COM reference only after all handler state is
        // cleared and the source borrow is gone; its Release can reenter.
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
                    // Raw pointer motion goes into the shared camera mapping
                    // unchanged; the rendered buffer corrects the vertical
                    // orientation when presented.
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

    pub(super) fn paint_preview(&self, hwnd: HWND) {
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: `hwnd` is our preview child window and `paint` is valid.
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        if let Some(bitmap) = *self.preview_bitmap.borrow() {
            // SAFETY: `hdc` is valid for the active paint cycle.
            let memory_dc = unsafe { CreateCompatibleDC(Some(hdc)) };
            if !memory_dc.0.is_null() {
                // SAFETY: the bitmap handle is owned by this module.
                let previous = unsafe { SelectObject(memory_dc, HGDIOBJ(bitmap.0)) };
                // The DIB is rendered at the pane size clamped to
                // MAX_OFFSCREEN_EDGE; blitting the raw pane size on a >2048 px
                // pane would read past the bitmap and leave garbage rows. Blit
                // exactly the bitmap extent; the remainder on those extreme
                // panes is not painted.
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

impl Default for PreviewHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PreviewHandler {
    fn drop(&mut self) {
        // Unload may be skipped on an error path or by reentrancy, so Drop must
        // still detach the window and free the last GDI bitmap itself.
        self.destroy_preview_window();
        ACTIVE_COM_OBJECTS.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(super) fn shell_error_to_hresult(error: ShellError) -> windows::core::Error {
    windows::core::Error::new(HRESULT(0x8000_4005_u32 as i32), format!("{error}"))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
