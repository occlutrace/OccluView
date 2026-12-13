use crate::offscreen::scene_types::{ContactPaintSource, EntryContact, PreparedSceneEntry};
use crate::offscreen::{
    PreparedScene, PreparedSceneTopology, PreparedSceneUpdate, SculptBufferUpdateStats,
    SculptTopologyDelta,
};
use super::SPARSE_WRITE_MAX_TOUCHED_VERTICES;
use crate::contact_texture::GpuContactMaterial;
use crate::gpu::SculptGeometry;
use crate::pipeline::Renderer;
use occluview_core::{MeshKind, Vertex};
use std::mem::size_of;

impl PreparedScene {
    /// Overwrite the matching entry's vertex buffer with fresh CPU vertices.
    /// The vertex count must match. Indices, counts and texture stay as uploaded.
    /// Returns `false` when no entry matches or the count differs.
    pub fn write_entry_vertices(
        &self,
        renderer: &Renderer,
        topology: &PreparedSceneTopology,
        vertices: &[Vertex],
    ) -> bool {
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.topology == *topology)
        else {
            return false;
        };
        if u32::try_from(vertices.len()) != Ok(entry.mesh.vertex_count) {
            return false;
        }
        renderer
            .queue()
            .write_buffer(&entry.mesh.vertex_buffer, 0, bytemuck::cast_slice(vertices));
        true
    }

    /// Overwrite the vertices at `touched` (strictly ascending, in range) of
    /// the matching entry. Contiguous ids are coalesced into one write per run;
    /// above `SPARSE_WRITE_MAX_TOUCHED_VERTICES` the whole buffer is written instead.
    /// Returns `false` when no entry matches, the count differs, or `touched`
    /// is unsorted or out of range.
    pub fn write_entry_vertices_sparse(
        &self,
        renderer: &Renderer,
        topology: &PreparedSceneTopology,
        vertices: &[Vertex],
        touched: &[usize],
    ) -> bool {
        // The run-coalescing below needs `touched` strictly ascending and
        // in-range. Validate in release builds as well: skipping a
        // bad id would report a successful upload while leaving part of the
        // GPU shadow stale, and an unsorted id could make a range slice panic.
        if !touched.windows(2).all(|pair| pair[0] < pair[1])
            || touched.iter().any(|&id| id >= vertices.len())
        {
            return false;
        }
        debug_assert!(
            touched.windows(2).all(|pair| pair[0] < pair[1]),
            "write_entry_vertices_sparse requires strictly ascending touched ids"
        );
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.topology == *topology)
        else {
            return false;
        };
        if u32::try_from(vertices.len()) != Ok(entry.mesh.vertex_count) {
            return false;
        }
        let queue = renderer.queue();
        if touched.len() > SPARSE_WRITE_MAX_TOUCHED_VERTICES {
            queue.write_buffer(&entry.mesh.vertex_buffer, 0, bytemuck::cast_slice(vertices));
            return true;
        }
        let stride = size_of::<Vertex>() as u64;
        let mut run_start: Option<usize> = None;
        let mut prev = usize::MAX;
        for &id in touched {
            match run_start {
                Some(_) if id == prev + 1 => {}
                Some(start) => {
                    queue.write_buffer(
                        &entry.mesh.vertex_buffer,
                        start as u64 * stride,
                        bytemuck::cast_slice(&vertices[start..=prev]),
                    );
                    run_start = Some(id);
                }
                None => run_start = Some(id),
            }
            prev = id;
        }
        if let Some(start) = run_start {
            queue.write_buffer(
                &entry.mesh.vertex_buffer,
                start as u64 * stride,
                bytemuck::cast_slice(&vertices[start..=prev]),
            );
        }
        true
    }

    /// Apply appended vertices and changed face rows to an existing triangle
    /// entry. Retired slots stay degenerate through the active stroke and the
    /// committed mesh compacts them once the stroke closes.
    pub fn write_entry_sculpt_delta(
        &mut self,
        renderer: &Renderer,
        topology: &PreparedSceneTopology,
        delta: &SculptTopologyDelta,
    ) -> Option<SculptBufferUpdateStats> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.topology == *topology)?;
        if entry.kind != MeshKind::TriangleMesh {
            return None;
        }
        entry
            .mesh
            .write_sculpt_delta(renderer.device(), renderer.queue(), delta, entry.wireframe)
    }

    /// Reconcile a newly prepared entry with the current live sculpt arrays.
    /// This is the cold path after a scene prepare or a rejected delta.
    pub fn write_entry_sculpt_geometry(
        &mut self,
        renderer: &Renderer,
        topology: &PreparedSceneTopology,
        vertices: &[Vertex],
        indices: &[u32],
    ) -> Option<SculptBufferUpdateStats> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.topology == *topology)?;
        if entry.kind != MeshKind::TriangleMesh {
            return None;
        }
        entry.mesh.write_sculpt_geometry(
            renderer.device(),
            renderer.queue(),
            SculptGeometry {
                vertices,
                indices,
                draw_wireframe: entry.wireframe,
            },
        )
    }

    /// Number of GPU-resident layer entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether this prepared scene contains no layers.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Re-upload the entry's contact material when the update revision differs;
/// drop it when the update carries none.
pub(super) fn sync_entry_contact(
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
    entry.contact = update.contact.as_ref().map(|source| EntryContact {
        material: GpuContactMaterial::upload(
            renderer,
            device,
            queue,
            source.field(),
            entry.texture.as_ref(),
        ),
        revision: source.revision(),
    });
}
