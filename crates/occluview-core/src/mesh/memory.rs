//! CPU and GPU memory estimates for a mesh, including the picking tree and wireframe buffers.

use super::bvh::TriangleBvh;
use super::{Mesh, MeshKind, Vertex};

impl Mesh {
    /// Estimated CPU bytes for geometry, texture, and picking tree; saturates at `u64::MAX`.
    #[must_use]
    pub fn estimated_memory_bytes(&self) -> u64 {
        let vertex_bytes = self.vertices.capacity().saturating_mul(size_of::<Vertex>());
        let index_bytes = self.indices.capacity().saturating_mul(size_of::<u32>());
        let texture_bytes = self
            .texture
            .as_ref()
            .map_or(0, super::texture::MeshTexture::allocation_bytes);
        let estimated_bvh_bytes = if self.kind == MeshKind::TriangleMesh && !self.indices.is_empty()
        {
            TriangleBvh::peak_memory_bytes_for_triangles(self.triangle_count())
        } else {
            0
        };
        let actual_bvh_bytes = self
            .bvh
            .get()
            .map_or(0, TriangleBvh::estimated_memory_bytes);
        let bvh_bytes = estimated_bvh_bytes.max(actual_bvh_bytes);
        u64::try_from(vertex_bytes)
            .unwrap_or(u64::MAX)
            .saturating_add(u64::try_from(index_bytes).unwrap_or(u64::MAX))
            .saturating_add(u64::try_from(texture_bytes).unwrap_or(u64::MAX))
            .saturating_add(bvh_bytes)
    }

    /// Estimated GPU bytes for geometry, optional wireframe, and texture; saturates at `u64::MAX`.
    #[must_use]
    pub fn estimated_gpu_memory_bytes(&self, include_wireframe: bool) -> u64 {
        let vertex_bytes = self.vertices.len().saturating_mul(size_of::<Vertex>());
        let index_bytes = self.indices.len().saturating_mul(size_of::<u32>());
        let mut total = Self::gpu_buffer_capacity_bytes(vertex_bytes)
            .saturating_add(Self::gpu_buffer_capacity_bytes(index_bytes));
        if include_wireframe && self.kind == MeshKind::TriangleMesh {
            let wireframe_bytes = index_bytes.saturating_mul(2);
            total = total.saturating_add(Self::gpu_buffer_capacity_bytes(wireframe_bytes));
        }
        if let Some(texture) = &self.texture {
            total = total.saturating_add(u64::try_from(texture.rgba().len()).unwrap_or(u64::MAX));
        }
        total
    }

    /// GPU buffer size for `required` bytes: the next power of two with a four-byte floor, and
    /// above 256 MiB one eighth of headroom, so a large mesh does not take twice its size on the
    /// card. Saturates at `u64::MAX`.
    #[must_use]
    pub fn gpu_buffer_capacity_bytes(required: usize) -> u64 {
        const LARGE_BUFFER_BYTES: u64 = 256 << 20;
        let required = u64::try_from(required.max(4)).unwrap_or(u64::MAX);
        if required > LARGE_BUFFER_BYTES {
            return required
                .saturating_add(required / 8)
                .checked_next_multiple_of(4)
                .unwrap_or(u64::MAX);
        }
        required.checked_next_power_of_two().unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests;
