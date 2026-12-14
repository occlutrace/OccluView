//! Viewer-side camera, picking, sizing and overlay helpers.

pub(crate) mod axis_gizmo;
mod camera;
mod picking;
pub(crate) mod lasso_capture;
mod viewport_size;

pub(crate) use axis_gizmo::{paint_axis_gizmo, AxisGizmoInput};
pub(crate) use camera::{
    build_proj_matrix, build_view_matrix, camera_studio_light_dir, gpu_camera,
    home_camera_for_scene,
};
pub(crate) use picking::{
    orbit_delta_from_drag, pick_layer_hit, pick_scene_hit, pick_scene_point,
    project_world_to_viewport, viewport_orbit_drag_active, viewport_pan_drag_active, viewport_ray,
    zoom_factor_from_scroll, OrthoProjector,
};
pub(crate) use viewport_size::{
    desired_render_extent_px, render_extent_change_requires_rerender, DEFAULT_RENDER_EXTENT_PX,
};
