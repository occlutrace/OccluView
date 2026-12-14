use eframe::egui_wgpu::wgpu;
use std::sync::OnceLock;

static GRAPHICS: OnceLock<String> = OnceLock::new();

/// Record the adapter from the first frame; later calls are ignored.
pub(crate) fn note_graphics(info: &wgpu::AdapterInfo) {
    let _ = GRAPHICS.set(format!(
        "{} ({:?}, {:?})",
        info.name, info.backend, info.device_type
    ));
}

pub(crate) fn graphics() -> Option<&'static str> {
    GRAPHICS.get().map(String::as_str)
}
