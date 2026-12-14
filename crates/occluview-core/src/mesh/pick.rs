use glam::Vec3;

use super::bvh::{DirtyVertexRay, TriangleBvh};
use super::{LiveRayPick, Mesh, MeshKind, Vertex};

impl Mesh {
    /// Nearest triangle hit along a ray in mesh-local coordinates, in millimetres.
    ///
    /// `direction` need not be normalized. `keep` sees each hit point and can
    /// reject it; the nearest accepted hit wins. Returns the triangle index (a
    /// chunk of three entries in [`Mesh::indices`]) and the hit point, or `None`
    /// for a point cloud, an empty index list, or a miss. A non-finite origin or
    /// a zero or non-finite direction returns `None`.
    pub fn pick_ray_local<K>(&self, origin: Vec3, direction: Vec3, keep: K) -> Option<(usize, Vec3)>
    where
        K: Fn(Vec3) -> bool,
    {
        if self.kind != MeshKind::TriangleMesh || self.indices.is_empty() {
            return None;
        }
        let bvh = self
            .bvh
            .get_or_init(|| TriangleBvh::build(&self.vertices, &self.indices));
        bvh.pick(&self.vertices, &self.indices, origin, direction, keep)
            .map(|hit| (hit.triangle_index, hit.point))
    }

    /// Nearest hit against live editor vertices and optional live indices.
    ///
    /// The picking tree must already be warm; this never builds it.
    /// `query.vertices` must be at least as long as [`Mesh::vertices`], and
    /// `query.indices`, when supplied, must hold three entries per triangle.
    /// Returns the same as [`Mesh::pick_ray_local`], or `None` when the mesh cannot be picked.
    pub fn pick_ray_local_with_vertices<K>(
        &self,
        query: LiveRayPick<'_>,
        keep: K,
    ) -> Option<(usize, Vec3)>
    where
        K: Fn(Vec3) -> bool,
    {
        if self.kind != MeshKind::TriangleMesh
            || self.indices.is_empty()
            || query.vertices.len() < self.vertices.len()
            || query.indices.is_some_and(|indices| indices.len() % 3 != 0)
        {
            return None;
        }
        let bvh = self.bvh.get()?;
        let indices = query.indices.unwrap_or(&self.indices);
        bvh.pick_with_dirty_vertices(DirtyVertexRay { query, indices }, keep)
            .map(|hit| (hit.triangle_index, hit.point))
    }

    /// Unit normal of `triangle` from the live vertices and the mesh's indices.
    ///
    /// `None` when `vertices` is shorter than [`Mesh::vertices`], the index count
    /// is not a multiple of three, the triangle or one of its indices is out of
    /// range, or the triangle is degenerate.
    #[must_use]
    pub fn triangle_normal_local_with_vertices(
        &self,
        vertices: &[Vertex],
        triangle: usize,
    ) -> Option<Vec3> {
        self.triangle_normal_local_with_geometry(vertices, &self.indices, triangle)
    }

    /// Unit normal of `triangle` from the given vertices and indices.
    ///
    /// Same conditions as [`Self::triangle_normal_local_with_vertices`], with the
    /// indices supplied by the caller.
    #[must_use]
    pub fn triangle_normal_local_with_geometry(
        &self,
        vertices: &[Vertex],
        indices: &[u32],
        triangle: usize,
    ) -> Option<Vec3> {
        if vertices.len() < self.vertices.len() || !indices.len().is_multiple_of(3) {
            return None;
        }
        let base = triangle.checked_mul(3)?;
        let corners = indices.get(base..base.checked_add(3)?)?;
        let [a, b, c] = corners else {
            return None;
        };
        let a = vertices.get(usize::try_from(*a).ok()?)?;
        let b = vertices.get(usize::try_from(*b).ok()?)?;
        let c = vertices.get(usize::try_from(*c).ok()?)?;
        let normal = (Vec3::from_array(b.position) - Vec3::from_array(a.position))
            .cross(Vec3::from_array(c.position) - Vec3::from_array(a.position))
            .normalize_or_zero();
        (normal.length_squared() > f32::EPSILON && normal.is_finite()).then_some(normal)
    }

    /// Build the picking BVH now to keep the first pick off the UI thread.
    pub fn warm_bvh(&self) {
        if self.kind == MeshKind::TriangleMesh && !self.indices.is_empty() {
            self.bvh
                .get_or_init(|| TriangleBvh::build(&self.vertices, &self.indices));
        }
    }

    /// Whether the picking BVH has already been built.
    #[inline]
    #[must_use]
    pub fn bvh_is_ready(&self) -> bool {
        self.bvh.get().is_some()
    }
}

#[cfg(test)]
mod tests;
