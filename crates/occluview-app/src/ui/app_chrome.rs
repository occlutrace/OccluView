//! Window chrome helpers: loads the app logo image and re-exports status overlay geometry.

use eframe::egui;

pub(crate) use crate::ui::status_row::status_overlay_rect;

pub(crate) fn load_app_logo_color_image() -> Option<egui::ColorImage> {
    let image = image::load_from_memory(include_bytes!("../../assets/windows/occluview.png"))
        .ok()?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let rgba = image.into_raw();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        &rgba,
    ))
}
