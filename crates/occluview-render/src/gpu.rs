//! GPU mesh: vertex and index buffers uploaded from `occluview_core::Mesh`.
//!
//! The CPU `Vertex` is `#[repr(C)]` and mapped directly to the WGSL vertex
//! layout (`position`, `normal`, `color`, `uv`) by a bytemuck cast.

use occluview_core::{Mesh, Vertex};

mod sculpt_delta;

pub(crate) use sculpt_delta::SculptGeometry;

/// A mesh resident on the GPU: vertex buffer, index buffer, and the index count
/// for the draw call.
pub struct GpuMesh {
    pub(crate) vertex_buffer: wgpu::Buffer,
    pub(crate) index_buffer: wgpu::Buffer,
    pub(crate) index_count: u32,
    pub(crate) wireframe_index_buffer: Option<wgpu::Buffer>,
    pub(crate) wireframe_index_count: u32,
    /// Vertex count (for `PointCloud` draws that don't use the index buffer).
    pub(crate) vertex_count: u32,
    pub(crate) live_index_count: u32,
    vertex_capacity_bytes: u64,
    index_capacity_bytes: u64,
    wireframe_index_capacity_bytes: u64,
}
impl GpuMesh {
    /// Upload a CPU mesh to the GPU. The mesh's vertices and indices are
    /// copied into fresh `wgpu::Buffer`s with `COPY_DST` usage.
    pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, mesh: &Mesh) -> Self {
        Self::upload_with_wireframe(device, queue, mesh, false)
    }

    /// Upload a CPU mesh and optionally prepare a line-list index buffer for a
    /// technical wireframe overlay.
    pub fn upload_with_wireframe(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mesh: &Mesh,
        include_wireframe: bool,
    ) -> Self {
        let vertices = mesh.vertices();
        let indices = mesh.indices();

        let vertex_bytes: &[u8] = bytemuck::cast_slice(vertices);
        let vertex_capacity_bytes = Mesh::gpu_buffer_capacity_bytes(vertex_bytes.len());
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occluview vertex buffer"),
            size: vertex_capacity_bytes,
            usage: wgpu::BufferUsages::VERTEX
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        if !vertex_bytes.is_empty() {
            queue.write_buffer(&vertex_buffer, 0, vertex_bytes);
        }

        let index_bytes: &[u8] = bytemuck::cast_slice(indices);
        let index_capacity_bytes = Mesh::gpu_buffer_capacity_bytes(index_bytes.len());
        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occluview index buffer"),
            size: index_capacity_bytes,
            usage: wgpu::BufferUsages::INDEX
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        if !index_bytes.is_empty() {
            queue.write_buffer(&index_buffer, 0, index_bytes);
        }

        let (wireframe_index_buffer, wireframe_index_count, wireframe_index_capacity_bytes) =
            if include_wireframe && !mesh.is_point_cloud() && !indices.is_empty() {
                let wireframe_indices = wireframe_indices_for_triangle_mesh(indices);
                let wireframe_index_bytes: &[u8] = bytemuck::cast_slice(&wireframe_indices);
                let capacity = Mesh::gpu_buffer_capacity_bytes(wireframe_index_bytes.len());
                let wireframe_index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("occluview wireframe index buffer"),
                    size: capacity,
                    usage: wgpu::BufferUsages::INDEX
                        | wgpu::BufferUsages::COPY_DST
                        | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&wireframe_index_buffer, 0, wireframe_index_bytes);
                (
                    Some(wireframe_index_buffer),
                    u32::try_from(wireframe_indices.len()).unwrap_or(u32::MAX),
                    capacity,
                )
            } else {
                (None, 0, 0)
            };

        Self {
            vertex_buffer,
            index_buffer,
            // Saturate, not wrap: wgpu indexes with u32 and a wrapped count
            // would draw the wrong triangles. Same treatment as
            // `wireframe_index_count`.
            index_count: u32::try_from(indices.len()).unwrap_or(u32::MAX),
            wireframe_index_buffer,
            wireframe_index_count,
            vertex_count: u32::try_from(vertices.len()).unwrap_or(u32::MAX),
            live_index_count: u32::try_from(indices.len()).unwrap_or(u32::MAX),
            vertex_capacity_bytes,
            index_capacity_bytes,
            wireframe_index_capacity_bytes,
        }
    }
    /// Vertex-buffer layout describing the `Vertex` struct to wgpu.
    pub(crate) fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                // position: vec3<f32> @ offset 0
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                // normal: vec3<f32> @ offset 12
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 12,
                    shader_location: 1,
                },
                // color: u8x4 @ offset 24 (integers; the shader divides by 255)
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Uint8x4,
                    offset: 24,
                    shader_location: 2,
                },
                // uv: vec2<f32> @ offset 28
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 28,
                    shader_location: 3,
                },
            ],
        }
    }

    /// Number of indices (the draw-call count).
    #[must_use]
    pub fn index_count(&self) -> u32 {
        self.index_count
    }

    /// Issue the draw for this mesh into `render_pass`. Triangle meshes use
    /// `draw_indexed`; point clouds use `draw` over all vertices.
    pub(crate) fn draw(&self, rpass: &mut wgpu::RenderPass<'_>, kind: occluview_core::MeshKind) {
        rpass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        match kind {
            occluview_core::MeshKind::TriangleMesh => {
                rpass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..self.index_count, 0, 0..1);
            }
            occluview_core::MeshKind::PointCloud => {
                rpass.draw(0..self.vertex_count, 0..1);
            }
        }
    }

    /// Issue a line-list draw for a prepared triangle-mesh wireframe overlay.
    pub(crate) fn draw_wireframe(&self, rpass: &mut wgpu::RenderPass<'_>) {
        let Some(index_buffer) = self.wireframe_index_buffer.as_ref() else {
            return;
        };
        if self.wireframe_index_count == 0 {
            return;
        }
        rpass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        rpass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        rpass.draw_indexed(0..self.wireframe_index_count, 0, 0..1);
    }

    #[must_use]
    pub(crate) fn has_wireframe_indices(&self) -> bool {
        self.wireframe_index_buffer.is_some() && self.wireframe_index_count > 0
    }
}
fn wireframe_indices_for_triangle_mesh(indices: &[u32]) -> Vec<u32> {
    let mut lines = Vec::with_capacity(indices.len() * 2);
    for tri in indices.as_chunks::<3>().0 {
        let a = tri[0];
        let b = tri[1];
        let c = tri[2];
        lines.extend_from_slice(&[a, b, b, c, c, a]);
    }
    lines
}
#[cfg(test)]
mod tests {
    use super::wireframe_indices_for_triangle_mesh;

    #[test]
    fn wireframe_indices_expand_triangles_to_line_pairs() {
        let indices = wireframe_indices_for_triangle_mesh(&[0, 1, 2, 2, 1, 3]);

        assert_eq!(indices, vec![0, 1, 1, 2, 2, 0, 2, 1, 1, 3, 3, 2]);
    }
}
