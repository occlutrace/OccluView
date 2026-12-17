//! Test-only helpers on the production `SlicePlaneMap` and `CutRuler` types.

use eframe::egui;

use super::{CutRuler, SliceBasis, SliceCam, SlicePlaneMap};

impl SlicePlaneMap {
    /// Build a mapping with the camera-derived slice basis.
    pub fn new(cam: SliceCam, image_rect: egui::Rect) -> Self {
        Self::new_with_basis(cam, image_rect, SliceBasis::from_normal(cam.normal))
    }
}

impl CutRuler {
    /// Active wall-thickness reading, when one is placed.
    pub fn thickness_reading_mm(&self) -> Option<f32> {
        self.thickness.map(|mark| mark.thickness_mm)
    }
}
