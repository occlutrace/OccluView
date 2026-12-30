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
        let mut total = Self::gpu_geometry_bytes(
            self.vertices.len(),
            self.indices.len(),
            include_wireframe && self.kind == MeshKind::TriangleMesh,
        );
        if let Some(texture) = &self.texture {
            total = total.saturating_add(u64::try_from(texture.rgba().len()).unwrap_or(u64::MAX));
        }
        total
    }

    /// What a scene holding one untextured triangle mesh of this size is admitted against:
    /// geometry, the picking tree at its peak and the GPU buffers with a wireframe.
    #[must_use]
    pub fn estimated_scene_bytes_for(triangles: usize, vertices: usize) -> u64 {
        let indices = triangles.saturating_mul(3);
        let geometry = vertices
            .saturating_mul(size_of::<Vertex>())
            .saturating_add(indices.saturating_mul(size_of::<u32>()));
        u64::try_from(geometry)
            .unwrap_or(u64::MAX)
            .saturating_add(TriangleBvh::peak_memory_bytes_for_triangles(triangles))
            .saturating_add(Self::gpu_geometry_bytes(vertices, indices, true))
    }

    fn gpu_geometry_bytes(vertices: usize, indices: usize, wireframe: bool) -> u64 {
        let index_bytes = indices.saturating_mul(size_of::<u32>());
        let wireframe_bytes = wireframe.then(|| index_bytes.saturating_mul(2));
        [vertices.saturating_mul(size_of::<Vertex>()), index_bytes]
            .into_iter()
            .chain(wireframe_bytes)
            .map(Self::gpu_buffer_capacity_bytes)
            .fold(0, u64::saturating_add)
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
