//! Orbit camera shared by the app, the shell preview and the thumbnail renderer.
//!
//! `target` is the view center; `orbit_pivot` is the point orbit gestures rotate
//! around, so the two differ after a pan or a cursor-anchored zoom. `pitch`
//! rotates the view about world X, then `yaw` rotates it about world Y;
//! positive `pitch` raises the eye. `orientation` overrides that pair for free
//! orbit, and orbit gestures wrap the angles to `[-π, π)` without a pole clamp.
//!
//! Positions are in millimeters and angles in radians. The only projection is
//! orthographic, sized by `orthographic_height`.

mod framing;
mod input;
mod movement;
mod orbit;
mod orientation;
mod presets;

use glam::{Quat, Vec3};

pub use input::{orbit_delta_from_pointer_motion, zoom_factor_from_scroll};
pub use presets::{CameraAxisView, CameraPreset};

/// Smallest orthographic view height in millimeters; zoom and framing clamp to it.
pub const MIN_ORTHOGRAPHIC_HEIGHT_MM: f32 = 0.01;

/// Share of the orthographic view height the framed diameter occupies.
pub const BBOX_FRAME_FILL: f32 = 0.7;

/// Largest orthographic view height in millimeters; zoom clamps to it.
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
    /// Point at the center of the view, in millimeters.
    pub target: Vec3,
    /// Point the orbit rotates around, in millimeters.
    pub orbit_pivot: Vec3,
    /// Distance from `target` to the eye in millimeters.
    pub distance: f32,
    /// Horizontal orbit angle in radians.
    pub yaw: f32,
    /// Vertical orbit angle in radians; positive raises the eye.
    pub pitch: f32,
    /// Free-orbit orientation as a unit quaternion; absent means derive from `yaw`/`pitch`.
    pub orientation: Option<Quat>,
    /// Projection mode used to render the view.
    pub projection: CameraProjection,
    /// Visible height of the orthographic view in millimeters.
    pub orthographic_height: f32,
    /// Vertical field of view in radians, expected in `(0, π)`; the orthographic
    /// projection ignores it and framing derives the eye distance from it.
    pub fovy: f32,
    /// Near clip distance in millimeters; orthographic `near` may be negative.
    pub near: f32,
    /// Far clip distance in millimeters.
    pub far: f32,
}

#[cfg(test)]
mod tests;
