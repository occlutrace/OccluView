use occluview_core::MeshKind;

use crate::offscreen::scene_types::{
    PreparedScene, PreparedSceneEntry, PreparedSceneTopology, SculptSurfaceFeedbackRequest,
};
use crate::pipeline::{Renderer, SculptSurfaceFeedbackBindings};

/// Whether a layer at `opacity` draws in the blended pass; values below 0.999 are translucent.
pub(in crate::offscreen) fn uses_blended_pass(opacity: f32) -> bool {
    opacity < 0.999
}

impl PreparedSceneEntry {
    /// Group-2 bind group: contact field, else the layer texture, else the fallback.
    fn material_bind_group<'a>(&'a self, fallback: &'a wgpu::BindGroup) -> &'a wgpu::BindGroup {
        if let Some(contact) = self.contact.as_ref() {
            return contact.material.bind_group();
        }
        self.texture
            .as_ref()
            .map_or(fallback, |texture| &texture.bind_group)
    }
}

impl PreparedScene {
    /// Draw visible entries in entry order through the opaque pass, the blended pass,
    /// and the wireframe pass for triangle meshes; no clipping plane is applied.
    pub fn draw(
        &self,
        renderer: &Renderer,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        fallback_texture_bg: &wgpu::BindGroup,
    ) {
        let clip_bg = renderer.disabled_clip_bind_group();
        self.draw_with_clip(renderer, rpass, camera_bg, fallback_texture_bg, clip_bg);
    }

    /// Draw visible entries in entry order through the opaque pass, the blended pass,
    /// and the wireframe pass for triangle meshes with `clip_bg`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_with_clip(
        &self,
        renderer: &Renderer,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        fallback_texture_bg: &wgpu::BindGroup,
        clip_bg: &wgpu::BindGroup,
    ) {
        for entry in self
            .entries
            .iter()
            .filter(|entry| entry.visible && !uses_blended_pass(entry.opacity))
        {
            renderer.draw(
                rpass,
                camera_bg,
                &entry.mesh_bind_group,
                entry.material_bind_group(fallback_texture_bg),
                clip_bg,
                &entry.mesh,
                entry.kind,
            );
        }
        for entry in self
            .entries
            .iter()
            .filter(|entry| entry.visible && uses_blended_pass(entry.opacity))
        {
            renderer.draw_transparent(
                rpass,
                camera_bg,
                &entry.mesh_bind_group,
                entry.material_bind_group(fallback_texture_bg),
                clip_bg,
                &entry.mesh,
                entry.kind,
            );
        }
        for entry in self.entries.iter().filter(|entry| {
            entry.visible && entry.wireframe && entry.kind == MeshKind::TriangleMesh
        }) {
            renderer.draw_wireframe(
                rpass,
                camera_bg,
                &entry.mesh_bind_group,
                entry.material_bind_group(fallback_texture_bg),
                clip_bg,
                &entry.mesh,
            );
        }
    }

    /// Entry at `target_index` when it is visible, a triangle mesh and matches `topology`.
    fn sculpt_target(
        &self,
        target_index: usize,
        topology: &PreparedSceneTopology,
    ) -> Option<&PreparedSceneEntry> {
        self.entries.get(target_index).filter(|entry| {
            entry.visible && entry.kind == MeshKind::TriangleMesh && entry.topology == *topology
        })
    }

    /// Draw the display-only Sculpt surface field for one prepared entry.
    ///
    /// Returns `false` without drawing when the entry is missing, hidden, not
    /// a triangle mesh, or has a different topology.
    pub fn draw_sculpt_surface_feedback(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        request: SculptSurfaceFeedbackRequest<'_>,
    ) -> bool {
        let Some(entry) = self.sculpt_target(request.target_index, request.topology) else {
            return false;
        };
        request.renderer.draw_sculpt_surface_feedback(
            rpass,
            SculptSurfaceFeedbackBindings {
                camera_bg: request.camera_bg,
                mesh_bg: &entry.mesh_bind_group,
                clip_bg: request.clip_bg,
                mesh: &entry.mesh,
            },
        );
        true
    }

    /// Whether the target entry is visible, a triangle mesh, and matches `topology`.
    #[must_use]
    pub fn has_visible_sculpt_target(
        &self,
        target_index: usize,
        topology: &PreparedSceneTopology,
    ) -> bool {
        self.sculpt_target(target_index, topology).is_some()
    }

    /// Draw the cut-away side of every visible triangle mesh as a translucent
    /// ghost. Call after [`Self::draw_with_clip`] with the same clip bind group.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_ghost_side(
        &self,
        renderer: &Renderer,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        fallback_texture_bg: &wgpu::BindGroup,
        clip_bg: &wgpu::BindGroup,
    ) {
        for entry in self
            .entries
            .iter()
            .filter(|entry| entry.visible && entry.kind == MeshKind::TriangleMesh)
        {
            renderer.draw_ghost(
                rpass,
                camera_bg,
                &entry.mesh_bind_group,
                entry.material_bind_group(fallback_texture_bg),
                clip_bg,
                &entry.mesh,
            );
        }
    }
}
