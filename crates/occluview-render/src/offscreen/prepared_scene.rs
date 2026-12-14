use super::scene_types::{ContactPaintSource, EntryContact, PreparedSceneEntry};
use super::{PreparedScene, PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate};
use crate::contact_texture::GpuContactMaterial;
use crate::gpu::GpuMesh;
use crate::pipeline::Renderer;
use crate::texture::GpuTexture;

pub(super) mod draw;
mod sculpt_io;

use sculpt_io::sync_entry_contact;

/// Inputs for the display-only Sculpt surface feedback pass.
pub struct SculptSurfaceFeedbackRequest<'a> {
    renderer: &'a Renderer,
    camera_bg: &'a wgpu::BindGroup,
    clip_bg: &'a wgpu::BindGroup,
    target_index: usize,
    topology: &'a PreparedSceneTopology,
}

impl<'a> SculptSurfaceFeedbackRequest<'a> {
    /// Build a request for the display-only Sculpt surface feedback pass on one prepared entry.
    #[must_use]
    pub fn new(
        renderer: &'a Renderer,
        camera_bg: &'a wgpu::BindGroup,
        clip_bg: &'a wgpu::BindGroup,
        target_index: usize,
        topology: &'a PreparedSceneTopology,
    ) -> Self {
        Self {
            renderer,
            camera_bg,
            clip_bg,
            target_index,
            topology,
        }
    }
}

impl EntryContact {
    fn upload(
        renderer: &Renderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        source: &ContactPaintSource,
        texture: Option<&GpuTexture>,
    ) -> Self {
        Self {
            material: GpuContactMaterial::upload(renderer, device, queue, source.field(), texture),
            revision: source.revision(),
        }
    }
}

impl PreparedScene {
    pub(super) fn upload(renderer: &Renderer, sources: &[PreparedSceneSource<'_>]) -> Self {
        let device = renderer.device();
        let queue = renderer.queue();
        let entries = sources
            .iter()
            .map(|source| {
                let topology = PreparedSceneTopology::from_mesh(source.mesh);
                let mesh =
                    GpuMesh::upload_with_wireframe(device, queue, source.mesh, source.wireframe);
                let uniform_buffer = renderer.mesh_uniform_buffer();
                queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&source.uniform));
                let mesh_bind_group = renderer.mesh_bind_group(&uniform_buffer);
                let texture = source
                    .mesh
                    .texture()
                    .map(|texture| GpuTexture::upload(renderer, device, queue, texture));
                let contact = source.contact.as_ref().map(|source| {
                    EntryContact::upload(renderer, device, queue, source, texture.as_ref())
                });
                PreparedSceneEntry {
                    mesh,
                    uniform_buffer,
                    mesh_bind_group,
                    texture,
                    contact,
                    kind: source.mesh.kind(),
                    topology,
                    opacity: source.uniform.opacity,
                    visible: source.visible,
                    wireframe: source.wireframe,
                }
            })
            .collect();
        Self { entries }
    }

    /// Upload a multi-mesh scene into GPU memory for repeated draws.
    #[must_use]
    pub fn prepare(renderer: &Renderer, sources: &[PreparedSceneSource<'_>]) -> Self {
        Self::upload(renderer, sources)
    }

    /// Update uniforms, visibility, wireframe and contact paint without
    /// re-uploading mesh buffers.
    ///
    /// Returns `false` without writing anything when the entry count or a
    /// topology identity differs, or when a layer requests wireframe without
    /// stored wireframe indices; the caller must rebuild the scene.
    pub fn update(&mut self, renderer: &Renderer, updates: &[PreparedSceneUpdate]) -> bool {
        if self.entries.len() != updates.len() {
            return false;
        }
        if self
            .entries
            .iter()
            .zip(updates)
            .any(|(entry, update)| entry.topology != update.topology)
        {
            return false;
        }
        if self
            .entries
            .iter()
            .zip(updates)
            .any(|(entry, update)| update.wireframe && !entry.mesh.has_wireframe_indices())
        {
            return false;
        }
        let device = renderer.device();
        let queue = renderer.queue();
        for (entry, update) in self.entries.iter_mut().zip(updates) {
            queue.write_buffer(
                &entry.uniform_buffer,
                0,
                bytemuck::bytes_of(&update.uniform),
            );
            entry.opacity = update.uniform.opacity;
            entry.visible = update.visible;
            entry.wireframe = update.wireframe;
            sync_entry_contact(entry, renderer, device, queue, update);
        }
        true
    }
}
