//! GPU mesh: vertex and index buffers from `occluview_core::Mesh`. The CPU
//! `Vertex` is `#[repr(C)]` and cast directly to the WGSL layout.

use occluview_core::{Mesh, MeshKind, Vertex};

pub(crate) mod sculpt_buffers;

pub(crate) use sculpt_buffers::SculptGeometry;
pub use sculpt_buffers::{
    SculptBufferUpdateStats, SculptFaceUpdate, SculptTopologyDelta, SculptVertexUpdate,
};

/// Vertex and index buffers for one uploaded mesh, plus optional wireframe indices.
pub struct GpuMesh {
    pub(crate) vertex_buffer: wgpu::Buffer,
    pub(crate) index_buffer: wgpu::Buffer,
    /// Index count to draw; may exceed `live_index_count` because collapsed
    /// triangle rows stay allocated.
    pub(crate) index_count: u32,
    pub(crate) wireframe_index_buffer: Option<wgpu::Buffer>,
    pub(crate) wireframe_index_count: u32,
    /// Vertex count, for point-cloud draws.
    pub(crate) vertex_count: u32,
    /// Index count of live triangles.
    pub(crate) live_index_count: u32,
    vertex_capacity_bytes: u64,
    index_capacity_bytes: u64,
    wireframe_index_capacity_bytes: u64,
}

impl GpuMesh {
    /// Upload a CPU mesh into fresh buffers with `COPY_DST` usage.
    pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, mesh: &Mesh) -> Self {
        Self::upload_with_wireframe(device, queue, mesh, false)
    }

    /// Upload a CPU mesh and optionally expand its triangles into line indices for
    /// wireframe drawing; wireframe indices are built only for non-empty triangle meshes.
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
            // Saturate, not wrap: a wrapped count would draw the wrong triangles.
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

    pub(crate) fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 12,
                    shader_location: 1,
                },
                // color is u8x4; the shader divides by 255
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Uint8x4,
                    offset: 24,
                    shader_location: 2,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 28,
                    shader_location: 3,
                },
            ],
        }
    }

    /// Issue the draw: indexed for triangle meshes, plain for point clouds.
    pub(crate) fn draw(&self, rpass: &mut wgpu::RenderPass<'_>, kind: MeshKind) {
        rpass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        match kind {
            MeshKind::TriangleMesh => {
                rpass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..self.index_count, 0, 0..1);
            }
            MeshKind::PointCloud => {
                rpass.draw(0..self.vertex_count, 0..1);
            }
        }
    }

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

/// Expand each triangle into its three edges; trailing indices that do not fill a
/// triangle are ignored.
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
    use core::mem::{offset_of, size_of};
    use occluview_core::Vertex;
    use super::{wireframe_indices_for_triangle_mesh, GpuMesh};

    #[test]
    fn wireframe_indices_expand_triangles_to_line_pairs() {
        let indices = wireframe_indices_for_triangle_mesh(&[0, 1, 2, 2, 1, 3]);

        assert_eq!(indices, vec![0, 1, 1, 2, 2, 0, 2, 1, 1, 3, 3, 2]);
    }

    #[test]
    fn a_trailing_index_run_that_cannot_form_a_triangle_is_ignored() {
        let indices = wireframe_indices_for_triangle_mesh(&[0, 1, 2, 3]);

        assert_eq!(indices, vec![0, 1, 1, 2, 2, 0]);
    }

    #[test]
    fn vertex_layout_matches_the_cpu_vertex() {
        let layout = GpuMesh::vertex_layout();
        assert_eq!(layout.array_stride, size_of::<Vertex>() as u64);

        let expected = [
            (offset_of!(Vertex, position), 0, wgpu::VertexFormat::Float32x3),
            (offset_of!(Vertex, normal), 1, wgpu::VertexFormat::Float32x3),
            (offset_of!(Vertex, color), 2, wgpu::VertexFormat::Uint8x4),
            (offset_of!(Vertex, uv), 3, wgpu::VertexFormat::Float32x2),
        ];
        assert_eq!(layout.attributes.len(), expected.len());
        for (attribute, (offset, shader_location, format)) in
            layout.attributes.iter().zip(expected)
        {
            assert_eq!(
                (attribute.offset, attribute.shader_location, attribute.format),
                (offset as u64, shader_location, format)
            );
        }
    }
}
