//! GPU camera uniform shared by the mesh, sculpt and cap shaders; layout follows WGSL.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use occluview_core::Camera;

/// Uniform filled by `Renderer::set_camera`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GpuCamera {
    /// Column-major world-to-view matrix.
    pub view: [f32; 16],
    /// Column-major view-to-clip matrix.
    pub projection: [f32; 16],
    /// Key light direction in world space; the shader normalizes it.
    pub light_dir: [f32; 3],
    /// Point-splat viewport width in pixels; zero from `new`.
    pub pad0: f32,
    /// Eye position in world space.
    pub camera_pos: [f32; 3],
    /// Point-splat viewport height in pixels; zero from `new`.
    pub pad1: f32,
}

impl GpuCamera {
    /// Fill the uniform from camera matrices, a light direction and an eye position.
    #[must_use]
    pub fn new(view: Mat4, projection: Mat4, light_dir: Vec3, camera_pos: Vec3) -> Self {
        Self {
            view: view.to_cols_array(),
            projection: projection.to_cols_array(),
            light_dir: light_dir.to_array(),
            pad0: 0.0,
            camera_pos: camera_pos.to_array(),
            pad1: 0.0,
        }
    }
}

/// Right-handed view matrix for the shared orbital camera.
#[must_use]
pub fn camera_view_matrix(camera: &Camera) -> Mat4 {
    glam::camera::rh::view::look_at_mat4(camera.eye(), camera.target, camera.view_up())
}

/// Orthographic projection at `aspect` (w/h), clamped to a 0.001 floor; depth 0..1.
#[must_use]
pub fn camera_ortho_proj_matrix(camera: &Camera, aspect: f32) -> Mat4 {
    let half_height = camera.orthographic_height * 0.5;
    let half_width = half_height * aspect.max(0.001);
    glam::camera::rh::proj::directx::orthographic(
        -half_width,
        half_width,
        -half_height,
        half_height,
        camera.near,
        camera.far,
    )
}

#[cfg(test)]
mod tests;
