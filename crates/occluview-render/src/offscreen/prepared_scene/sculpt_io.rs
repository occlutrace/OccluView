use std::mem::size_of;

use occluview_core::{MeshKind, Vertex};

use crate::offscreen::{PreparedScene, PreparedSceneTopology};
use crate::offscreen::scene_types::PreparedSceneEntry;
use crate::gpu::{SculptBufferUpdateStats, SculptGeometry, SculptTopologyDelta};
use crate::pipeline::Renderer;

/// Above this many touched vertices a sparse update writes the whole buffer.
const SPARSE_WRITE_MAX_TOUCHED_VERTICES: usize = 8192;

impl PreparedScene {
    fn entry(&self, topology: &PreparedSceneTopology) -> Option<&PreparedSceneEntry> {
        self.entries.iter().find(|entry| entry.topology == *topology)
    }

    fn entry_mut(&mut self, topology: &PreparedSceneTopology) -> Option<&mut PreparedSceneEntry> {
        self.entries.iter_mut().find(|entry| entry.topology == *topology)
    }

    /// Overwrite the vertex buffer of the first entry matching `topology`; `false` if
    /// no match or count differs.
    pub fn write_entry_vertices(
        &self,
        renderer: &Renderer,
        topology: &PreparedSceneTopology,
        vertices: &[Vertex],
    ) -> bool {
        let Some(entry) = self.entry(topology) else {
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

    /// Overwrite the vertex ids in `touched` of the first entry matching `topology`;
    /// `touched` must be strictly ascending. Contiguous runs coalesce into one write;
    /// more than `SPARSE_WRITE_MAX_TOUCHED_VERTICES` writes the whole buffer. Returns
    /// `false` on an unsorted or out-of-range id, no match, or a count mismatch.
    pub fn write_entry_vertices_sparse(
        &self,
        renderer: &Renderer,
        topology: &PreparedSceneTopology,
        vertices: &[Vertex],
        touched: &[usize],
    ) -> bool {
        // An unchecked id would leave the GPU copy stale or panic on a slice.
        if !touched.windows(2).all(|pair| pair[0] < pair[1])
            || touched.iter().any(|&id| id >= vertices.len())
        {
            return false;
        }
        let Some(entry) = self.entry(topology) else {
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

    /// Apply appended and moved vertices and rewired faces from `delta` to the first
    /// entry matching `topology`. `None` if no entry matches, the entry is not a
    /// triangle mesh, or the buffer validation rejects the delta.
    pub fn write_entry_sculpt_delta(
        &mut self,
        renderer: &Renderer,
        topology: &PreparedSceneTopology,
        delta: &SculptTopologyDelta,
    ) -> Option<SculptBufferUpdateStats> {
        let entry = self.entry_mut(topology)?;
        if entry.kind != MeshKind::TriangleMesh {
            return None;
        }
        entry
            .mesh
            .write_sculpt_delta(renderer.device(), renderer.queue(), delta, entry.wireframe)
    }

    /// Replace the buffers of the first entry matching `topology` from the live sculpt
    /// arrays, rebuilding wireframe rows when the entry draws wireframe. `None` if no
    /// entry matches, the entry is not a triangle mesh, or the buffer validation rejects
    /// the geometry.
    pub fn write_entry_sculpt_geometry(
        &mut self,
        renderer: &Renderer,
        topology: &PreparedSceneTopology,
        vertices: &[Vertex],
        indices: &[u32],
    ) -> Option<SculptBufferUpdateStats> {
        let entry = self.entry_mut(topology)?;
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
}
