//! Named dental viewpoints and principal-axis views.

use glam::Vec3;

use crate::bbox::Aabb;

use super::{framing::fit_orthographic_view, Camera};

/// Named dental viewpoints; occlusal looks down, the others along ±X or ±Z.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CameraPreset {
    /// Looking down at the model.
    Occlusal,
    /// View from +Z, looking along -Z.
    Buccal,
    /// View from -Z, looking along +Z.
    Lingual,
    /// View from +X, looking along -X.
    Mesial,
    /// View from -X, looking along +X.
    Distal,
}

/// Principal axis direction used by the axis gizmo and axis snapping.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CameraAxisView {
    /// Eye on the +X side, looking toward -X.
    PositiveX,
    /// Eye on the -X side, looking toward +X.
    NegativeX,
    /// Eye above, looking down along -Y.
    PositiveY,
    /// Eye below, looking up along +Y.
    NegativeY,
    /// Eye on the +Z side, looking toward -Z.
    PositiveZ,
    /// Eye on the -Z side, looking toward +Z.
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

    /// Unit vector from the target toward the eye for this view.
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

    /// Yaw and pitch in radians that place the eye on this axis.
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

    /// Frame `bbox` for this preset; `Camera::default()` on an invalid box, a negative or non-finite `fovy`, a `fovy` at or above π, or a non-finite fit.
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

/// Frame `bbox` at `yaw`/`pitch`; half diagonal (1 mm floor) radius; default on an invalid box, `fovy` or fit.
fn frame_planar(bbox: Aabb, fovy: f32, yaw: f32, pitch: f32) -> Camera {
    let mut camera = Camera::default();
    if bbox.is_empty()
        || !bbox.min.is_finite()
        || !bbox.max.is_finite()
        || !fovy.is_finite()
        || fovy < 0.0
        || fovy >= core::f32::consts::PI
    {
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
    /// Set yaw and pitch to axis and rotate target about orbit_pivot; distance and clip unchanged.
    pub fn snap_to_axis(&mut self, axis: CameraAxisView) {
        let orientation_before = self.resolved_orientation();
        let (yaw, pitch) = axis.axis_yaw_pitch();
        self.set_yaw_pitch(yaw, pitch);
        self.rotate_view_center_by_orientation_change(orientation_before);
    }
}
