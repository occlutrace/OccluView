use occluview_core::MeshKind;

use super::scene_types::ContactPaintSource;
use super::{PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate};
use crate::contact_texture::GpuContactMaterial;
use crate::gpu::GpuMesh;
use crate::pipeline::Renderer;
use crate::texture::GpuTexture;

pub(super) mod draw;
mod sculpt_io;

/// Multi-mesh scene uploaded once to GPU memory.
pub struct PreparedScene {
    entries: Vec<PreparedSceneEntry>,
}

/// GPU buffers and draw state for one prepared layer.
struct PreparedSceneEntry {
    mesh: GpuMesh,
    uniform_buffer: wgpu::Buffer,
    mesh_bind_group: wgpu::BindGroup,
    texture: Option<GpuTexture>,
    contact: Option<EntryContact>,
    kind: MeshKind,
    topology: PreparedSceneTopology,
    opacity: f32,
    visible: bool,
    wireframe: bool,
}

struct EntryContact {
    material: GpuContactMaterial,
    revision: u64,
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
    /// Upload a multi-mesh scene into GPU memory for repeated draws.
    #[must_use]
    pub fn prepare(renderer: &Renderer, sources: &[PreparedSceneSource<'_>]) -> Self {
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
                let contact = source.contact.as_ref().map(|paint| {
                    EntryContact::upload(renderer, device, queue, paint, texture.as_ref())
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

    /// Returns `false` without writing anything when the entry count or a
    /// topology identity differs, or when a triangle-mesh layer with live
    /// indices requests wireframe without stored wireframe indices; the caller
    /// must rebuild the scene.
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
            .any(|(entry, update)| {
                entry.kind == MeshKind::TriangleMesh
                    && entry.mesh.live_index_count > 0
                    && update.wireframe
                    && !entry.mesh.has_wireframe_indices()
            })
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

    /// Number of GPU-resident layer entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the scene holds no layers.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn sync_entry_contact(
    entry: &mut PreparedSceneEntry,
    renderer: &Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    update: &PreparedSceneUpdate,
) {
    let wanted = update.contact.as_ref().map(ContactPaintSource::revision);
    let bound = entry.contact.as_ref().map(|contact| contact.revision);
    if wanted == bound {
        return;
    }
    entry.contact = update
        .contact
        .as_ref()
        .map(|source| EntryContact::upload(renderer, device, queue, source, entry.texture.as_ref()));
}
