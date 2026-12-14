//! Orbit camera shared by the app, the shell preview and the thumbnail renderer.
//! Positions are millimeters, angles radians, and the only projection is orthographic.

mod framing;
mod input;
mod movement;
mod orbit;
mod orientation;
mod presets;

use glam::{Quat, Vec3};

pub use input::{orbit_delta_from_pointer_motion, zoom_factor_from_scroll};
pub use presets::{CameraAxisView, CameraPreset};

/// Smallest orthographic view height, millimeters.
pub const MIN_ORTHOGRAPHIC_HEIGHT_MM: f32 = 0.01;

/// Share of the view height that the framed diameter occupies.
pub const BBOX_FRAME_FILL: f32 = 0.7;

const MAX_ORTHOGRAPHIC_HEIGHT_MM: f32 = 1.0e6;

/// Projection model used to render the camera.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CameraProjection {
    /// Parallel projection sized by `orthographic_height`.
    Orthographic,
}

/// Orbit camera with a target, angles and clip planes.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    /// Point that orbit gestures rotate around, millimeters.
    pub orbit_pivot: Vec3,
    /// Eye distance from `target`, millimeters.
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Free-orbit orientation; `None` derives from `yaw` and `pitch`.
    pub orientation: Option<Quat>,
    pub orthographic_height: f32,
    /// Vertical field of view, radians; orthographic ignores it.
    pub fovy: f32,
    /// Near clip distance, millimeters; may be negative for orthographic.
    pub near: f32,
    pub far: f32,
}

#[cfg(test)]
mod tests;
