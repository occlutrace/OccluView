//! One-time record of the graphics adapter summary shown in the About dialog.

use std::sync::OnceLock;

use eframe::egui_wgpu::wgpu;

static GRAPHICS: OnceLock<String> = OnceLock::new();

/// Record the adapter summary once during startup; later calls are ignored.
pub fn note_graphics(info: &wgpu::AdapterInfo) {
    // The first adapter summary wins; a second call leaves it unchanged.
    drop(GRAPHICS.set(format!(
        "{} ({:?}, {:?})",
        info.name, info.backend, info.device_type
    )));
}

/// Adapter summary for the About dialog, or `None` when no adapter was recorded.
pub fn graphics() -> Option<&'static str> {
    GRAPHICS.get().map(String::as_str)
}
