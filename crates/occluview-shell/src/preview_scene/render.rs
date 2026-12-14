use glam::{Mat4, Vec3};
use occluview_core::{Camera, Scene, SceneMesh};
use occluview_render::{GpuCamera, GpuMeshUniform, PreparedSceneSource, ViewportSpec};

use crate::ShellError;

use super::PreviewSceneState;

#[cfg(test)]
const PREVIEW_DARK_BACKGROUND_SRGB: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

impl PreviewSceneState {
    #[cfg(test)]
    pub(crate) fn render_rgba(&self, size_px: [u16; 2]) -> Result<Vec<u8>, ShellError> {
        self.render_rgba_with_background(size_px, PREVIEW_DARK_BACKGROUND_SRGB)
    }

    /// Sets the wireframe flag on every mesh and returns whether any changed.
    pub(crate) fn set_wireframe(&mut self, enabled: bool) -> bool {
        let mut changed = false;
        for entry in self.scene.meshes_mut() {
            if entry.wireframe != enabled {
                entry.wireframe = enabled;
                changed = true;
            }
        }
        if changed {
            self.prepared_scene = self
                .offscreen
                .prepare_scene(&prepared_scene_sources(&self.scene));
        }
        changed
    }

    /// Whether the first mesh draws wireframe; the preview scene holds one mesh.
    pub(crate) fn is_wireframe(&self) -> bool {
        self.scene
            .meshes()
            .first()
            .is_some_and(|entry| entry.wireframe)
    }

    /// Render one top-down RGBA8 frame of `size_px` over `background` (sRGB
    /// components); each edge is at least 1 pixel and callers clamp it to
    /// `MAX_OFFSCREEN_EDGE`. A failure retires the shared renderer and is returned
    /// unchanged.
    pub(crate) fn render_rgba_with_background(
        &self,
        size_px: [u16; 2],
        background: [f64; 4],
    ) -> Result<Vec<u8>, ShellError> {
        #[cfg(test)]
        let _guard = occluview_core::test_support::acquire_render_test_guard("shell");

        let width = size_px[0].max(1);
        let height = size_px[1].max(1);
        let aspect = f32::from(width) / f32::from(height.max(1));
        let mut camera = self.camera;
        camera.fit_clip_planes_to_bbox(self.scene.bbox());
        let gpu_camera = GpuCamera::new(
            build_view_matrix(&camera),
            build_proj_matrix(&camera, aspect),
            camera_studio_light_dir(&camera),
            camera.eye(),
        );
        let rgba = pollster::block_on(self.offscreen.render_prepared_viewport(
            &self.prepared_scene,
            &gpu_camera,
            ViewportSpec {
                size_px: [width, height],
                background,
            },
        ))
        .inspect_err(|_| {
            // Retire the shared renderer after any failure; the next load rebuilds it.
            crate::offscreen_factory::discard_shared_shell_offscreen(&self.offscreen);
        })?;
        // Rows are top-down; no flip is applied.
        Ok(rgba)
    }
}

fn scene_mesh_uniform(entry: &SceneMesh) -> GpuMeshUniform {
    GpuMeshUniform {
        model: Mat4::from(entry.transform).to_cols_array(),
        tint: entry.tint,
        opacity: entry.opacity,
        has_texture: u32::from(entry.mesh.texture().is_some()),
        show_orientation: 0,
        show_vertex_colors: u32::from(entry.show_vertex_colors),
        show_texture: u32::from(entry.show_texture),
        measured_map: 0,
        ..GpuMeshUniform::identity()
    }
}

pub(super) fn prepared_scene_sources(scene: &Scene) -> Vec<PreparedSceneSource<'_>> {
    scene
        .meshes()
        .iter()
        .map(|entry| PreparedSceneSource {
            mesh: &entry.mesh,
            uniform: scene_mesh_uniform(entry),
            visible: entry.visible,
            wireframe: entry.wireframe,
            // The Explorer preview shows a scan, never a measurement.
            contact: None,
        })
        .collect()
}

fn build_view_matrix(camera: &Camera) -> Mat4 {
    occluview_render::camera_view_matrix(camera)
}

fn build_proj_matrix(camera: &Camera, aspect: f32) -> Mat4 {
    occluview_render::camera_ortho_proj_matrix(camera, aspect)
}

fn camera_studio_light_dir(camera: &Camera) -> Vec3 {
    let forward = camera.view_direction();
    let up = camera.view_up();
    let right = forward.cross(up).normalize_or_zero();
    (-forward + up * 0.32 + right * 0.22).normalize_or_zero()
}

#[cfg(test)]
mod tests;
