//! Camera model and the dental occlusal default framing, shared by the app and the thumbnail renderer.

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

/// Smallest orthographic height in mm; zoom clamps to it.
pub const MIN_ORTHOGRAPHIC_HEIGHT_MM: f32 = 0.01;

/// Fraction of the framed height a fitted bounding sphere fills.
pub const BBOX_FRAME_FILL: f32 = 0.7;
/// Zoom-out ceiling in mm; keeps the projection matrix finite.
pub(super) const MAX_ORTHOGRAPHIC_HEIGHT_MM: f32 = 1.0e6;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
/// Projection model used to render the camera.
pub enum CameraProjection {
    /// Parallel projection sized by `orthographic_height`.
    Orthographic,
}

#[derive(Copy, Clone, Debug, PartialEq)]
/// Orbit camera with a target, angles and clip planes.
pub struct Camera {
    /// Point at the centre of the view, in millimetres.
    pub target: Vec3,
    /// Point the orbit rotates around, in millimetres.
    pub orbit_pivot: Vec3,
    /// Eye distance from `target` along the view direction, in millimetres.
    pub distance: f32,
    /// Horizontal orbit angle in radians.
    pub yaw: f32,
    /// Vertical orbit angle in radians; positive raises the eye.
    pub pitch: f32,
    /// Free-orbit orientation; absent means derive from `yaw`/`pitch`.
    pub orientation: Option<Quat>,
    /// Projection mode used to render the view.
    pub projection: CameraProjection,
    /// Visible height of the orthographic view in millimetres.
    pub orthographic_height: f32,
    /// Vertical field of view in radians.
    pub fovy: f32,
    /// Near clip distance in millimetres; orthographic `near` may be negative.
    pub near: f32,
    /// Far clip distance in millimetres.
    pub far: f32,
}

#[cfg(test)]
mod tests;
