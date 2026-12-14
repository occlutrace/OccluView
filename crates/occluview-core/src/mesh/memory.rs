use super::bvh::TriangleBvh;
use super::{Mesh, MeshKind, Vertex};

impl Mesh {
    /// Estimated CPU bytes: vertex and index buffer capacities, texture RGBA capacity, the build peak of the picking tree for a non-empty triangle mesh, and its resident size once built, taking the larger of the two; saturates at `u64::MAX`.
    #[must_use]
    pub fn estimated_memory_bytes(&self) -> u64 {
        let vertex_bytes = self.vertices.capacity().saturating_mul(size_of::<Vertex>());
        let index_bytes = self.indices.capacity().saturating_mul(size_of::<u32>());
        let texture_bytes = self
            .texture
            .as_ref()
            .map_or(0, |texture| texture.rgba.capacity());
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

    /// Estimated GPU bytes: vertex and index buffers rounded up to powers of two with a four-byte floor, the optional wireframe index buffer (twice the index bytes, rounded by the same rule, when `include_wireframe` is true for a non-empty triangle mesh), and texture RGBA bytes; saturates at `u64::MAX`.
    #[must_use]
    pub fn estimated_gpu_memory_bytes(&self, include_wireframe: bool) -> u64 {
        let vertex_bytes = self.vertices.len().saturating_mul(size_of::<Vertex>());
        let index_bytes = self.indices.len().saturating_mul(size_of::<u32>());
        let mut total = Self::gpu_buffer_capacity_bytes(vertex_bytes)
            .saturating_add(Self::gpu_buffer_capacity_bytes(index_bytes));
        if include_wireframe && self.kind == MeshKind::TriangleMesh && !self.indices.is_empty() {
            let wireframe_bytes = index_bytes.saturating_mul(2);
            total = total.saturating_add(Self::gpu_buffer_capacity_bytes(wireframe_bytes));
        }
        if let Some(texture) = &self.texture {
            total = total.saturating_add(u64::try_from(texture.rgba.len()).unwrap_or(u64::MAX));
        }
        total
    }

    /// Round `required` up to the next power of two, with a floor of four bytes; saturates at `u64::MAX`.
    #[must_use]
    pub fn gpu_buffer_capacity_bytes(required: usize) -> u64 {
        u64::try_from(required.max(4))
            .unwrap_or(u64::MAX)
            .checked_next_power_of_two()
            .unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::Mesh;

    #[test]
    fn gpu_buffer_capacity_rounds_up_to_a_power_of_two_and_saturates() {
        assert_eq!(Mesh::gpu_buffer_capacity_bytes(0), 4);
        assert_eq!(Mesh::gpu_buffer_capacity_bytes(3), 4);
        assert_eq!(Mesh::gpu_buffer_capacity_bytes(4), 4);
        assert_eq!(Mesh::gpu_buffer_capacity_bytes(5), 8);
        assert_eq!(Mesh::gpu_buffer_capacity_bytes(9), 16);
        assert_eq!(Mesh::gpu_buffer_capacity_bytes(usize::MAX), u64::MAX);
    }
}
