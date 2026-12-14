//! Named dental viewpoints and principal-axis views.

use glam::Vec3;

use crate::bbox::Aabb;

use super::{framing::fit_orthographic_view, Camera};

/// Named dental viewpoints: occlusal from above, buccal from +Z, lingual from
/// -Z, mesial from +X, distal from -X.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CameraPreset {
    Occlusal,
    Buccal,
    Lingual,
    Mesial,
    Distal,
}

/// Principal axis direction used by the axis gizmo and axis snapping.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CameraAxisView {
    PositiveX,
    NegativeX,
    PositiveY,
    NegativeY,
    PositiveZ,
    NegativeZ,
}

impl CameraAxisView {
    /// Every axis view in label order.
    pub const ALL: [Self; 6] = [
        Self::PositiveX,
        Self::NegativeX,
        Self::PositiveY,
        Self::NegativeY,
        Self::PositiveZ,
        Self::NegativeZ,
    ];

    /// Display label such as `"+X"`.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PositiveX => "+X",
            Self::NegativeX => "-X",
            Self::PositiveY => "+Y",
            Self::NegativeY => "-Y",
            Self::PositiveZ => "+Z",
            Self::NegativeZ => "-Z",
        }
    }

    /// Unit vector along this axis, pointing to the eye side.
    #[must_use]
    pub const fn direction(self) -> Vec3 {
        match self {
            Self::PositiveX => Vec3::X,
            Self::NegativeX => Vec3::NEG_X,
            Self::PositiveY => Vec3::Y,
            Self::NegativeY => Vec3::NEG_Y,
            Self::PositiveZ => Vec3::Z,
            Self::NegativeZ => Vec3::NEG_Z,
        }
    }

    #[must_use]
    const fn axis_yaw_pitch(self) -> (f32, f32) {
        match self {
            Self::PositiveX => (core::f32::consts::FRAC_PI_2, 0.0),
            Self::NegativeX => (-core::f32::consts::FRAC_PI_2, 0.0),
            Self::PositiveY => (0.0, core::f32::consts::FRAC_PI_2),
            Self::NegativeY => (0.0, -core::f32::consts::FRAC_PI_2),
            Self::PositiveZ => (0.0, 0.0),
            Self::NegativeZ => (core::f32::consts::PI, 0.0),
        }
    }
}

impl CameraPreset {
    /// Every preset in declaration order.
    pub const ALL: [Self; 5] = [
        Self::Occlusal,
        Self::Buccal,
        Self::Lingual,
        Self::Mesial,
        Self::Distal,
    ];

    /// Display label matching the variant name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Occlusal => "Occlusal",
            Self::Buccal => "Buccal",
            Self::Lingual => "Lingual",
            Self::Mesial => "Mesial",
            Self::Distal => "Distal",
        }
    }

    /// Frame `bbox`, centered on the box. Falls back to `Camera::default()`
    /// for an empty or non-finite box, or a non-finite fit.
    #[must_use]
    pub fn frame_bbox(self, bbox: Aabb, fovy: f32) -> Camera {
        match self {
            Self::Occlusal => Camera::default().frame_occlusal(bbox, fovy),
            Self::Buccal => frame_planar(bbox, fovy, 0.0, 0.0),
            Self::Lingual => frame_planar(bbox, fovy, core::f32::consts::PI, 0.0),
            Self::Mesial => frame_planar(bbox, fovy, core::f32::consts::FRAC_PI_2, 0.0),
            Self::Distal => frame_planar(bbox, fovy, -core::f32::consts::FRAC_PI_2, 0.0),
        }
    }
}

fn frame_planar(bbox: Aabb, fovy: f32, yaw: f32, pitch: f32) -> Camera {
    let mut camera = Camera::default();
    if bbox.is_empty() || !bbox.min.is_finite() || !bbox.max.is_finite() {
        return camera;
    }

    let size = bbox.size();
    let radius = (0.5 * size.length()).max(1.0);

    camera.focus_on(bbox.center());
    camera.set_yaw_pitch(yaw, pitch);
    fit_orthographic_view(&mut camera, bbox, radius, fovy);
    if camera.orthographic_height.is_finite() && camera.distance.is_finite() {
        camera
    } else {
        Camera::default()
    }
}

impl Camera {
    /// Snap the camera rig to an axis-aligned view around the orbit pivot.
    pub fn snap_to_axis(&mut self, axis: CameraAxisView) {
        let orientation_before = self.resolved_orientation();
        let (yaw, pitch) = axis.axis_yaw_pitch();
        self.set_yaw_pitch(yaw, pitch);
        self.rotate_view_center_by_orientation_change(orientation_before);
    }
}
