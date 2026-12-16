//! Viewer-side camera, picking, sizing and overlay helpers.

pub mod axis_gizmo;

mod camera;

pub mod lasso_capture;

mod picking;

mod viewport_size;

pub use axis_gizmo::{AxisGizmoInput, paint_axis_gizmo};
#[cfg(any(test, feature = "test-support"))]
pub use camera::{build_proj_matrix, build_view_matrix};
pub use camera::{gpu_camera, home_camera_for_scene};
pub use picking::{
    OrthoProjector, orbit_delta_from_drag, pick_layer_hit, pick_scene_hit, pick_scene_point,
    project_world_to_viewport, viewport_orbit_drag_active, viewport_pan_drag_active, viewport_ray,
};
pub use viewport_size::{
    DEFAULT_RENDER_EXTENT_PX, desired_render_extent_px, render_extent_change_requires_rerender,
};
