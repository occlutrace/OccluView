//! Prepared-scene draw passes for opaque, blended, wireframe, ghost, and sculpt feedback.

use occluview_core::MeshKind;

use super::{PreparedScene, PreparedSceneEntry};
use crate::offscreen::scene_types::{
    PreparedSceneDrawRequest, PreparedSceneTopology, SculptSurfaceFeedbackRequest,
};
use crate::pipeline::{MeshBindGroups, Renderer, SculptSurfaceFeedbackBindings};

pub(in crate::offscreen) fn uses_blended_pass(opacity: f32) -> bool {
    opacity < 0.999
}

impl PreparedSceneEntry {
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
    /// Draw visible entries in entry order through opaque, blended, and wireframe
    /// passes with no clipping.
    pub fn draw(
        &self,
        renderer: &Renderer,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        fallback_texture_bg: &wgpu::BindGroup,
    ) {
        let clip_bg = renderer.disabled_clip_bind_group();
        self.draw_with_clip(
            rpass,
            PreparedSceneDrawRequest {
                renderer,
                camera_bg,
                fallback_texture_bg,
                clip_bg,
            },
        );
    }

    /// Draw visible entries in entry order through opaque, blended, and wireframe
    /// passes with `clip_bg`.
    pub fn draw_with_clip(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        request: PreparedSceneDrawRequest<'_>,
    ) {
        for entry in self
            .entries
            .iter()
            .filter(|entry| entry.visible && !uses_blended_pass(entry.opacity))
        {
            let bindings = MeshBindGroups {
                camera: request.camera_bg,
                mesh: &entry.mesh_bind_group,
                texture: entry.material_bind_group(request.fallback_texture_bg),
                clip: request.clip_bg,
            };
            request
                .renderer
                .draw(rpass, &bindings, &entry.mesh, entry.kind);
        }
        for entry in self
            .entries
            .iter()
            .filter(|entry| entry.visible && uses_blended_pass(entry.opacity))
        {
            let bindings = MeshBindGroups {
                camera: request.camera_bg,
                mesh: &entry.mesh_bind_group,
                texture: entry.material_bind_group(request.fallback_texture_bg),
                clip: request.clip_bg,
            };
            request
                .renderer
                .draw_transparent(rpass, &bindings, &entry.mesh, entry.kind);
        }
        for entry in self.entries.iter().filter(|entry| {
            entry.visible && entry.wireframe && entry.kind == MeshKind::TriangleMesh
        }) {
            let bindings = MeshBindGroups {
                camera: request.camera_bg,
                mesh: &entry.mesh_bind_group,
                texture: entry.material_bind_group(request.fallback_texture_bg),
                clip: request.clip_bg,
            };
            request
                .renderer
                .draw_wireframe(rpass, &bindings, &entry.mesh);
        }
    }

    fn sculpt_target(
        &self,
        target_index: usize,
        topology: &PreparedSceneTopology,
    ) -> Option<&PreparedSceneEntry> {
        self.entries.get(target_index).filter(|entry| {
            entry.visible && entry.kind == MeshKind::TriangleMesh && entry.topology == *topology
        })
    }

    /// Draw the display-only Sculpt surface field; `false` when no visible triangle mesh matches.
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

    /// Draw the cut-away side of every visible triangle mesh as a translucent ghost.
    pub fn draw_ghost_side(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        request: PreparedSceneDrawRequest<'_>,
    ) {
        for entry in self
            .entries
            .iter()
            .filter(|entry| entry.visible && entry.kind == MeshKind::TriangleMesh)
        {
            let bindings = MeshBindGroups {
                camera: request.camera_bg,
                mesh: &entry.mesh_bind_group,
                texture: entry.material_bind_group(request.fallback_texture_bg),
                clip: request.clip_bg,
            };
            request.renderer.draw_ghost(rpass, &bindings, &entry.mesh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::uses_blended_pass;

    #[test]
    fn opacity_at_the_blend_threshold_stays_opaque() {
        assert!(!uses_blended_pass(0.999));
        assert!(uses_blended_pass(0.999_f32.next_down()));
    }
}
