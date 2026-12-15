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
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::panic,
        reason = "camera tests assert projection and view matrices with exact expectations"
    )]

    use core::mem::{offset_of, size_of};

    use glam::{Mat4, Vec3};

    use super::*;

    #[test]
    fn size_matches_wgsl_layout() {
        assert_eq!(size_of::<GpuCamera>(), 160);
    }

    #[test]
    fn camera_uniform_layout_matches_every_shader() {
        let sources = [
            ("mesh", include_str!("../shaders/mesh.wgsl")),
            ("cap", include_str!("../shaders/cap.wgsl")),
            ("sculpt_tool", include_str!("../shaders/sculpt_tool.wgsl")),
            (
                "sculpt_feedback",
                crate::sculpt_cursor::SCULPT_FEEDBACK_SHADER_SRC,
            ),
        ];
        for (name, source) in sources {
            let module = naga::front::wgsl::parse_str(source).expect("camera shader parses");
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .expect("camera shader validates");
            let (_, ty) = module
                .types
                .iter()
                .find(|(_, ty)| ty.name.as_deref() == Some("Camera"))
                .expect("shader declares the Camera struct");
            let naga::TypeInner::Struct { members, span } = &ty.inner else {
                panic!("Camera is a struct");
            };
            let offsets = members
                .iter()
                .map(|member| {
                    usize::try_from(member.offset).expect("Camera member offset fits usize")
                })
                .collect::<Vec<_>>();
            assert_eq!(
                offsets,
                [
                    offset_of!(GpuCamera, view),
                    offset_of!(GpuCamera, projection),
                    offset_of!(GpuCamera, light_dir),
                    offset_of!(GpuCamera, pad0),
                    offset_of!(GpuCamera, camera_pos),
                    offset_of!(GpuCamera, pad1),
                ],
                "{name} Camera member offsets"
            );
            assert_eq!(
                usize::try_from(*span).expect("Camera span fits usize"),
                size_of::<GpuCamera>(),
                "{name} Camera size"
            );
        }
    }

    #[test]
    fn constructs_from_glam() {
        let c = GpuCamera::new(Mat4::IDENTITY, Mat4::IDENTITY, Vec3::Y, Vec3::ZERO);
        assert_eq!(c.light_dir, [0.0, 1.0, 0.0]);
        assert_eq!(c.pad0, 0.0);
    }

    #[test]
    fn orthographic_projection_clamps_aspect_to_the_floor() {
        let camera = Camera {
            orthographic_height: 10.0,
            ..Camera::default()
        };
        let clamped = camera_ortho_proj_matrix(&camera, 0.0);
        assert_eq!(clamped, camera_ortho_proj_matrix(&camera, 0.001));
        assert!(clamped.x_axis.x > camera_ortho_proj_matrix(&camera, 1.0).x_axis.x);
    }
}
