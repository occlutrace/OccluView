//! In-slice measuring ruler for the Section panel: pixel mapping and distance or
//! thickness readings.

use eframe::egui;
use glam::Vec3;

use crate::{
    cut::probe_section::SliceProbe, measure::draw as measure_draw,
    measure::format as measure_format, settings::UnitDisplay, ui::theme,
};

#[cfg(any(test, feature = "test-support"))]
mod test_support;

/// Normal and offset tolerances for "the same section".
const PLANE_NORMAL_EPS: f32 = 1.0e-3;

/// Distance tolerance for matching section planes and in-plane points, in millimeters.
const PLANE_DISTANCE_EPS: f32 = 1.0e-3;

/// Minimum squared projected axis length for a usable slice basis hint.
const MIN_PROJECTED_AXIS_LENGTH_SQUARED: f32 = 1.0e-8;

/// Smallest half-extent accepted for slice camera framing, in millimeters.
pub(in crate::cut) const MIN_SLICE_HALF_EXTENT_MM: f32 = 0.1;

/// Slice camera framing for mapping panel pixels to section millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliceCam {
    /// Section focus point in world space.
    pub focus: Vec3,
    /// Section plane normal in world space.
    pub normal: Vec3,
    /// Orthographic half-extent (world mm) mapped to half the panel image.
    pub half_extent: f32,
}

impl SliceCam {
    /// Plane normal and offset, or `None` when the camera cannot define a finite plane.
    pub fn try_plane_signature(self) -> Option<(Vec3, f32)> {
        if !self.focus.is_finite() {
            return None;
        }
        let normal = self.normal.try_normalize()?;
        let offset = normal.dot(self.focus);
        if !(normal.is_finite() && offset.is_finite()) {
            return None;
        }
        Some(self.plane_signature())
    }

    fn plane_signature(self) -> (Vec3, f32) {
        let normal = self.normal.normalize_or(Vec3::Y);
        (normal, normal.dot(self.focus))
    }
}

/// Orthonormal in-plane axes of the section image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliceBasis {
    /// Screen-right axis in the section plane.
    pub right: Vec3,
    /// Screen-up axis in the section plane.
    pub up: Vec3,
}

impl Default for SliceBasis {
    fn default() -> Self {
        Self::from_normal(Vec3::Y)
    }
}

impl SliceBasis {
    /// Build a basis from a plane normal using the renderer's slice convention.
    pub fn from_normal(normal: Vec3) -> Self {
        let (right, up) = occluview_render::slice_view_basis(normal);
        Self { right, up }
    }

    /// Build a basis from a normal and view axis hints, projecting hints into the plane.
    pub fn from_view_axes(normal: Vec3, right_hint: Vec3, up_hint: Vec3) -> Self {
        let normal = normal.normalize_or(Vec3::Y);
        let projected_right = right_hint - normal * right_hint.dot(normal);
        if projected_right.is_finite()
            && projected_right.length_squared() > MIN_PROJECTED_AXIS_LENGTH_SQUARED
        {
            let right = projected_right.normalize();
            return Self {
                right,
                up: right.cross(normal).normalize_or(Vec3::Y),
            };
        }

        let projected_up = up_hint - normal * up_hint.dot(normal);
        if projected_up.is_finite()
            && projected_up.length_squared() > MIN_PROJECTED_AXIS_LENGTH_SQUARED
        {
            let up = projected_up.normalize();
            return Self {
                right: normal.cross(up).normalize_or(Vec3::X),
                up,
            };
        }

        Self::from_normal(normal)
    }
}

/// Panel-pixel to section-plane mapping in `f64`, centered on `focus`.
pub struct SlicePlaneMap {
    focus: Vec3,
    right: Vec3,
    up: Vec3,
    half_extent: f64,
    image_rect: egui::Rect,
}

/// Inputs for a zoom-to-cursor step on the section image.
pub struct CursorZoom {
    /// Section focus point before zooming.
    pub focus: Vec3,
    /// Orthographic half-extent before zooming, in millimeters.
    pub half_extent: f32,
    /// Screen rect of the section image.
    pub image_rect: egui::Rect,
    /// Cursor position in screen points.
    pub cursor: egui::Pos2,
    /// Ratio of new to old half-extent, below one magnifies.
    pub half_ratio: f32,
    /// In-plane axes of the section image.
    pub basis: SliceBasis,
}

impl SlicePlaneMap {
    /// Build a plane map for `cam`, `image_rect` and `basis`, clamping the half-extent.
    pub fn new_with_basis(cam: SliceCam, image_rect: egui::Rect, basis: SliceBasis) -> Self {
        Self {
            focus: cam.focus,
            right: basis.right,
            up: basis.up,
            half_extent: f64::from(cam.half_extent.max(MIN_SLICE_HALF_EXTENT_MM)),
            image_rect,
        }
    }

    /// Map a panel pixel to its world point on the section plane.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "World and panel coordinates are f32; f64 intermediates keep the mapping stable."
    )]
    pub fn panel_to_world(&self, pos: egui::Pos2) -> Vec3 {
        let w = f64::from(self.image_rect.width().max(1.0));
        let h = f64::from(self.image_rect.height().max(1.0));
        let ndc_x = (f64::from(pos.x - self.image_rect.left()) / w) * 2.0 - 1.0;
        let ndc_y = 1.0 - (f64::from(pos.y - self.image_rect.top()) / h) * 2.0;
        let a = ndc_x * self.half_extent;
        let b = ndc_y * self.half_extent;
        self.focus + self.right * (a as f32) + self.up * (b as f32)
    }

    /// World pan delta for a pointer drag by `drag_delta` on the panel.
    pub fn pan_delta_for_drag(&self, pointer: egui::Pos2, drag_delta: egui::Vec2) -> Vec3 {
        self.panel_to_world(pointer - drag_delta) - self.panel_to_world(pointer)
    }

    /// Map a world point on the section plane to its panel pixel.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "World and panel coordinates are f32; f64 intermediates keep the mapping stable."
    )]
    pub fn world_to_panel(&self, world: Vec3) -> egui::Pos2 {
        let d = world - self.focus;
        let ndc_x = f64::from(self.right.dot(d)) / self.half_extent;
        let ndc_y = f64::from(self.up.dot(d)) / self.half_extent;
        let w = f64::from(self.image_rect.width().max(1.0));
        let h = f64::from(self.image_rect.height().max(1.0));
        let px = (ndc_x * 0.5 + 0.5) * w;
        let py = (0.5 - ndc_y * 0.5) * h;
        egui::pos2(
            self.image_rect.left() + px as f32,
            self.image_rect.top() + py as f32,
        )
    }

    /// Zoom to cursor: the point under `cursor` keeps its pixel; `half_ratio < 1` magnifies.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "World and panel coordinates are f32; f64 intermediates keep the mapping stable."
    )]
    pub fn zoom_focus_at_cursor_with_basis(zoom: CursorZoom) -> (Vec3, f32) {
        let CursorZoom {
            focus,
            half_extent,
            image_rect,
            cursor,
            half_ratio,
            basis,
        } = zoom;
        let fallback = (focus, half_extent.max(MIN_SLICE_HALF_EXTENT_MM));
        if !focus.is_finite()
            || !image_rect.is_finite()
            || !cursor.is_finite()
            || !half_ratio.is_finite()
            || half_ratio <= 0.0
        {
            return fallback;
        }
        let right = basis.right;
        let up = basis.up;
        let half = f64::from(half_extent.max(MIN_SLICE_HALF_EXTENT_MM));
        let w = f64::from(image_rect.width().max(1.0));
        let h = f64::from(image_rect.height().max(1.0));
        let ndc_x = (f64::from(cursor.x - image_rect.left()) / w) * 2.0 - 1.0;
        let ndc_y = 1.0 - (f64::from(cursor.y - image_rect.top()) / h) * 2.0;
        let dir = right * (ndc_x as f32) + up * (ndc_y as f32);
        let world_cursor = focus + dir * (half as f32);
        // The anchor uses the half-extent the map will really frame.
        let new_half = ((half * f64::from(half_ratio)) as f32).max(MIN_SLICE_HALF_EXTENT_MM);
        let new_focus = world_cursor - dir * new_half;
        if !new_focus.is_finite() || !new_half.is_finite() {
            return fallback;
        }
        (new_focus, new_half)
    }

    /// Euclidean distance between two world points, in millimeters.
    pub fn distance_mm(a: Vec3, b: Vec3) -> f64 {
        let dx = f64::from(a.x) - f64::from(b.x);
        let dy = f64::from(a.y) - f64::from(b.y);
        let dz = f64::from(a.z) - f64::from(b.z);
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ThicknessMark {
    entry: Vec3,
    exit: Vec3,
    thickness_mm: f32,
}

/// Two-point distance or one-click wall thickness, dropped when the plane changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutRuler {
    anchors: Vec<Vec3>,
    thickness: Option<ThicknessMark>,
    plane: Option<(Vec3, f32)>,
}

impl CutRuler {
    /// Clear the measurement when the live plane differs from the placed plane.
    pub fn sync_plane(&mut self, cam: SliceCam) {
        let Some(live) = cam.try_plane_signature() else {
            self.clear();
            return;
        };
        let stale = self.plane.is_some_and(|(n, d)| {
            n.dot(live.0) < 1.0 - PLANE_NORMAL_EPS || (d - live.1).abs() > PLANE_DISTANCE_EPS
        });
        if stale {
            self.clear();
        }
    }

    /// Place a distance point; a third point starts over and drops any thickness.
    pub fn place(&mut self, world: Vec3, cam: SliceCam) {
        let Some(plane) = cam.try_plane_signature() else {
            return;
        };
        if !world.is_finite() {
            return;
        }
        self.thickness = None;
        if self.anchors.len() >= 2 {
            self.anchors.clear();
        }
        self.anchors.push(world);
        self.plane = Some(plane);
    }

    /// Store a wall-thickness mark; non-finite, negative or off-plane input is ignored.
    pub fn set_thickness(&mut self, entry: Vec3, exit: Vec3, thickness_mm: f32, cam: SliceCam) {
        if !entry.is_finite()
            || !exit.is_finite()
            || !thickness_mm.is_finite()
            || thickness_mm < 0.0
        {
            return;
        }
        let Some((normal, offset)) = cam.try_plane_signature() else {
            return;
        };
        let off_plane = |point: Vec3| {
            let distance = normal.dot(point) - offset;
            !distance.is_finite() || distance.abs() > PLANE_DISTANCE_EPS
        };
        if off_plane(entry) || off_plane(exit) {
            return;
        }
        self.anchors.clear();
        self.thickness = Some(ThicknessMark {
            entry,
            exit,
            thickness_mm,
        });
        self.plane = Some((normal, offset));
    }

    /// Drop all anchors, the thickness mark and the stored plane.
    pub fn clear(&mut self) {
        self.anchors.clear();
        self.thickness = None;
        self.plane = None;
    }

    #[cfg(test)]
    pub(super) fn anchors(&self) -> &[Vec3] {
        &self.anchors
    }

    /// Length of the placed two-point ruler in millimeters, or `None` without two anchors.
    pub fn distance_mm(&self) -> Option<f64> {
        if let [a, b] = self.anchors.as_slice() {
            Some(SlicePlaneMap::distance_mm(*a, *b))
        } else {
            None
        }
    }

    /// The stored wall-thickness mark as a slice probe, if any.
    pub fn thickness_probe(&self) -> Option<SliceProbe> {
        self.thickness.map(|mark| SliceProbe {
            entry: mark.entry,
            exit: mark.exit,
            thickness_mm: mark.thickness_mm,
        })
    }

    /// Paint the active thickness mark or ruler anchors through `map`.
    pub fn draw(
        &self,
        painter: &egui::Painter,
        map: &SlicePlaneMap,
        locale: &crate::i18n::LocaleManager,
        unit: UnitDisplay,
    ) {
        if let Some(mark) = self.thickness {
            let entry = map.world_to_panel(mark.entry);
            let exit = map.world_to_panel(mark.exit);
            measure_draw::thickness_ray(
                painter,
                entry,
                exit,
                &measure_format::format_length(f64::from(mark.thickness_mm), unit, locale),
            );
            return;
        }
        let points: Vec<egui::Pos2> = self
            .anchors
            .iter()
            .map(|w| map.world_to_panel(*w))
            .collect();
        match points.as_slice() {
            [a, b] => {
                measure_draw::segment(painter, *a, *b);
                measure_draw::anchor_dot(painter, *a);
                measure_draw::anchor_dot(painter, *b);
                if let Some(distance) = self.distance_mm() {
                    #[allow(
                        clippy::manual_midpoint,
                        reason = "preserve established label-pixel output"
                    )]
                    let mid = egui::pos2(
                        (a.x + b.x) * 0.5,
                        (a.y + b.y) * 0.5 - measure_draw::LABEL_LIFT_PX,
                    );
                    measure_draw::label_chip(
                        painter,
                        mid,
                        &measure_format::format_length(distance, unit, locale),
                        theme::ThemeTokens::from_painter(painter).text(),
                    );
                }
            }
            [a] => measure_draw::anchor_dot(painter, *a),
            _ => {}
        }
    }
}
