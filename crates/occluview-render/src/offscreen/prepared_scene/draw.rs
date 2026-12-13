use crate::offscreen::scene_types::PreparedSceneEntry;
use crate::offscreen::{PreparedScene, PreparedSceneTopology, SculptSurfaceFeedbackRequest};
use crate::pipeline::{Renderer, SculptSurfaceFeedbackBindings};
use occluview_core::MeshKind;

/// Whether the layer draws in the transparent pass; 0.999 is a cutoff, not opacity.
fn uses_blended_pass(opacity: f32) -> bool {
    opacity < 0.999
}

impl PreparedSceneEntry {
    /// Group-2 bind group: contact field, else the layer texture, else the fallback.
    /// All four draw paths must use this selection.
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
    /// Draw this GPU-resident scene into an existing render pass.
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

    /// Draw this GPU-resident scene with an explicit clip-plane bind group.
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

    /// Draw the display-only Sculpt surface field for one prepared entry.
    /// Both the scene index and topology token are checked, so a cursor from a
    /// replaced layer cannot light a neighbouring mesh.
    pub fn draw_sculpt_surface_feedback(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        request: SculptSurfaceFeedbackRequest<'_>,
    ) -> bool {
        let Some(entry) = self.entries.get(request.target_index) else {
            return false;
        };
        if !entry.visible
            || entry.kind != MeshKind::TriangleMesh
            || entry.topology != *request.topology
        {
            return false;
        }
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

    /// Whether the target entry is visible, a triangle mesh, and still described
    /// by `topology`.
    #[must_use]
    pub fn has_visible_sculpt_target(
        &self,
        target_index: usize,
        topology: &PreparedSceneTopology,
    ) -> bool {
        self.entries.get(target_index).is_some_and(|entry| {
            entry.visible && entry.kind == MeshKind::TriangleMesh && entry.topology == *topology
        })
    }

    /// Draw the cut-away side of every visible triangle mesh as a translucent
    /// ghost. Call after [`Self::draw_with_clip`]; `clip_bg` is the same clip
    /// bind group and the shader inverts the test. Point clouds, wireframes and
    /// a disabled clip are skipped.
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
