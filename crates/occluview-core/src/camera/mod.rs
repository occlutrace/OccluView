//! Camera model and the dental occlusal default framing.
//!
//! The default camera looks onto the occlusal plane (the chewing surface),
//! fit to the mesh bounding box; the app and the thumbnail renderer share it.

mod framing;
mod input;
mod movement;
mod orbit;
mod orientation;
mod presets;

use glam::{Quat, Vec3};

pub use input::{
    orbit_delta_from_pointer_motion, zoom_factor_from_scroll, CAD_ORBIT_DRAG_GAIN,
    CAD_ZOOM_SCROLL_SENSITIVITY,
};
pub use presets::{CameraAxisView, CameraPreset};

/// Smallest orthographic height anything will fit to.
///
/// Public because the Explorer preview fits its own camera and must use the
/// same floor.
pub const MIN_ORTHOGRAPHIC_HEIGHT_MM: f32 = 0.01;

/// Fraction of the framed height a fitted bounding sphere fills, in 0..1.
///
/// Shared by the fits here and the shell preview; the radius derivations around
/// it differ on purpose and stay separate. The thumbnail renderer applies its
/// own projected-span fills.
pub const BBOX_FRAME_FILL: f32 = 0.7;
/// Zoom-out ceiling in mm; keeps the projection matrix finite.
pub(super) const MAX_ORTHOGRAPHIC_HEIGHT_MM: f32 = 1.0e6;

/// Projection model used by the inspection camera.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CameraProjection {
    /// CAD-style view with no perspective scale distortion.
    Orthographic,
}

/// Orbital inspection camera.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Camera {
    /// World-space point at the center of the view plane.
    pub target: Vec3,
    /// World-space point that orbit gestures rotate around.
    pub orbit_pivot: Vec3,
    /// Distance from target to eye, in millimeters.
    pub distance: f32,
    /// Yaw (around world Y), in radians.
    pub yaw: f32,
    /// Pitch (elevation from the horizontal plane), in radians.
    pub pitch: f32,
    /// Free-orbit view orientation. When absent, the camera derives the
    /// orientation from `yaw`/`pitch` for simple exact-axis construction.
    pub orientation: Option<Quat>,
    /// Projection model used for the viewport.
    pub projection: CameraProjection,
    /// Orthographic viewport height in world millimeters.
    pub orthographic_height: f32,
    /// Vertical field of view, in radians.
    pub fovy: f32,
    /// Near plane, millimeters.
    pub near: f32,
    /// Far plane, millimeters.
    pub far: f32,
}

#[cfg(test)]
mod tests;
