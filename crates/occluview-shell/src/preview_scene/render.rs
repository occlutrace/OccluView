//! Preview scene GPU preparation and rendering for the preview pane.

use std::sync::Mutex;
use std::time::Instant;

use glam::{Mat4, Vec3};
use occluview_core::{Camera, Scene, SceneMesh};
use occluview_render::{
    GpuCamera, GpuMeshUniform, PreparedSceneSource, RenderDeadline, ViewportSpec,
    camera_ortho_proj_matrix, camera_view_matrix,
};
use occluview_thumbnail::render_thumb::DEFAULT_THUMBNAIL_TIMEOUT;

use crate::ShellError;
use crate::offscreen_factory::lock_by;

use super::PreviewSceneState;

// The shared offscreen renderer holds one camera and point-splat viewport;
// concurrent preview panes must not overwrite each other mid-frame.
static PREVIEW_RENDER_LOCK: Mutex<()> = Mutex::new(());

impl PreviewSceneState {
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
            #[cfg(test)]
            let _guard = occluview_core::test_support::acquire_render_test_guard("shell");
            self.prepared_scene = self
                .offscreen
                .prepare_scene(&prepared_scene_sources(&self.scene));
        }
        changed
    }

    /// Whether the first mesh draws as wireframe; `false` when the scene is empty.
    pub(crate) fn is_wireframe(&self) -> bool {
        self.scene
            .meshes()
            .first()
            .is_some_and(|entry| entry.wireframe)
    }

    /// Renders one top-down RGBA8 frame; a failure retires the shared renderer.
    pub(crate) fn render_rgba_with_background(
        &self,
        size_px: [u16; 2],
        background: [f64; 4],
    ) -> Result<Vec<u8>, ShellError> {
        #[cfg(test)]
        let _guard = occluview_core::test_support::acquire_render_test_guard("shell");
        // One deadline covers the turn to draw and the frame itself.
        let deadline = Instant::now() + DEFAULT_THUMBNAIL_TIMEOUT;
        let _render = lock_by(&PREVIEW_RENDER_LOCK, deadline)?;

        let width = size_px[0].max(1);
        let height = size_px[1].max(1);
        let aspect = f32::from(width) / f32::from(height);
        let mut camera = self.camera;
        camera.fit_clip_planes_to_bbox(self.scene.bbox());
        let gpu_camera = GpuCamera::new(
            camera_view_matrix(&camera),
            camera_ortho_proj_matrix(&camera, aspect),
            camera_studio_light_dir(&camera),
            camera.eye(),
        );
        let rgba = pollster::block_on(self.offscreen.render_prepared_viewport_with_deadline(
            &self.prepared_scene,
            &gpu_camera,
            ViewportSpec {
                size_px: [width, height],
                background,
            },
            RenderDeadline::after(deadline.saturating_duration_since(Instant::now())),
        ))
        .inspect_err(|_| {
            crate::offscreen_factory::discard_shared_shell_offscreen(&self.offscreen);
        })?;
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
            contact: None,
        })
        .collect()
}

fn camera_studio_light_dir(camera: &Camera) -> Vec3 {
    let forward = camera.view_direction();
    let up = camera.view_up();
    let right = forward.cross(up).normalize_or_zero();
    (-forward + up * 0.32 + right * 0.22).normalize_or_zero()
}

#[cfg(test)]
mod tests;
