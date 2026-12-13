//! Named dental viewpoints and principal-axis views.

use crate::bbox::Aabb;

use glam::Vec3;

use super::{Camera, CameraProjection, BBOX_FRAME_FILL, MIN_ORTHOGRAPHIC_HEIGHT_MM};

/// Named dental viewpoints: occlusal, buccal, lingual, mesial and distal.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CameraPreset {
    /// Occlusal, raised above the occlusal plane.
    Occlusal,
    /// Buccal, from +Z.
    Buccal,
    /// Lingual, from -Z.
    Lingual,
    /// Mesial, from +X.
    Mesial,
    /// Distal, from -X.
    Distal,
}

/// Principal axis direction used by the axis gizmo and axis snapping.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CameraAxisView {
    /// Eye on the positive X side of the target.
    PositiveX,
    /// Eye on the negative X side of the target.
    NegativeX,
    /// Eye on the positive Y side of the target.
    PositiveY,
    /// Eye on the negative Y side of the target.
    NegativeY,
    /// Eye on the positive Z side of the target.
    PositiveZ,
    /// Eye on the negative Z side of the target.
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

    /// Unit vector along this axis; the eye lies on this side of the target in this view.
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
    /// Every preset in toolbar order.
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

    /// Frame `bbox`; returns `Camera::default()` when `bbox` is empty.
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
    if bbox.is_empty() {
        return camera;
    }

    let size = bbox.size();
    let radius = (0.5 * size.length()).max(1.0);
    let half_fov = 0.5 * fovy;

    camera.focus_on(bbox.center());
    camera.set_yaw_pitch(yaw, pitch);
    camera.projection = CameraProjection::Orthographic;
    camera.fovy = fovy;
    camera.orthographic_height = (radius * 2.0 / BBOX_FRAME_FILL).max(MIN_ORTHOGRAPHIC_HEIGHT_MM);
    camera.distance = if half_fov > 1e-5 {
        radius / half_fov.tan() / BBOX_FRAME_FILL
    } else {
        radius * 2.0
    };
    camera.fit_clip_planes_to_bbox(bbox);
    camera
}

impl Camera {
    /// Snap the camera rig to an axis-aligned view around the orbit pivot.
    pub fn snap_to_axis(&mut self, axis: CameraAxisView) {
        let orientation_before = self.resolved_orientation();
        let (yaw, pitch) = axis.axis_yaw_pitch();
        self.set_yaw_pitch(yaw, pitch);
        let rotation = self.resolved_orientation() * orientation_before.inverse();
        self.rotate_view_center_around_pivot(rotation);
    }
}
