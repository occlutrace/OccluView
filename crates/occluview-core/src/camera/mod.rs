//! Camera model and the dental occlusal default framing.
//!
//! The default camera looks onto the occlusal plane, fit to the mesh bounding
//! box; the app and the thumbnail renderer share it.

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

/// Smallest orthographic height anything will fit to. Public so the Explorer
/// preview fits its own camera to the same floor.
pub const MIN_ORTHOGRAPHIC_HEIGHT_MM: f32 = 0.01;

/// Fraction of the framed height a fitted bounding sphere fills.
pub const BBOX_FRAME_FILL: f32 = 0.7;
/// Zoom-out ceiling in mm; keeps the projection matrix finite.
pub(super) const MAX_ORTHOGRAPHIC_HEIGHT_MM: f32 = 1.0e6;

/// Projection model used by the inspection camera.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CameraProjection {
    Orthographic,
}

/// Orbital inspection camera.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    pub orbit_pivot: Vec3,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Free-orbit orientation; absent means derive from `yaw`/`pitch`.
    pub orientation: Option<Quat>,
    pub projection: CameraProjection,
    pub orthographic_height: f32,
    pub fovy: f32,
    pub near: f32,
    pub far: f32,
}

#[cfg(test)]
mod tests;
