use super::scene_types::{EntryContact, PreparedSceneEntry};
use super::{PreparedScene, PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate};
use crate::contact_texture::GpuContactMaterial;
use crate::gpu::GpuMesh;
use crate::pipeline::Renderer;
use crate::texture::GpuTexture;

mod draw;
mod sculpt_io;

use sculpt_io::sync_entry_contact;

/// Inputs for the display-only Sculpt surface feedback pass. The request
/// keeps the target layer identity beside the GPU bindings so a stale cursor
/// cannot accidentally light a neighbouring mesh.
pub struct SculptSurfaceFeedbackRequest<'a> {
    renderer: &'a Renderer,
    camera_bg: &'a wgpu::BindGroup,
    clip_bg: &'a wgpu::BindGroup,
    target_index: usize,
    topology: &'a PreparedSceneTopology,
}

impl<'a> SculptSurfaceFeedbackRequest<'a> {
    /// Build a feedback request without copying any GPU state.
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
/// Above this many touched vertices, a sparse (per-run) vertex update switches
/// to a single whole-buffer write: the scattered soup runs would otherwise
/// cost more in per-call overhead than one big copy.
const SPARSE_WRITE_MAX_TOUCHED_VERTICES: usize = 8192;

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
                let contact = source.contact.as_ref().map(|source| EntryContact {
                    // The layer's own texture is bound with the field, so the
                    // paint sits on the scan rather than replacing it.
                    material: GpuContactMaterial::upload(
                        renderer,
                        device,
                        queue,
                        source.field(),
                        texture.as_ref(),
                    ),
                    revision: source.revision(),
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

    /// Update per-layer uniforms, visibility, wireframe and contact paint
    /// without re-uploading mesh buffers.
    ///
    /// `contact` is re-uploaded only when its revision differs from the bound
    /// one. Returns `false` when the entry count, topology token or wireframe
    /// capacity does not match and the scene must be rebuilt.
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
