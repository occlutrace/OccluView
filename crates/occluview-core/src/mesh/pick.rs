use glam::Vec3;

use super::bvh::{DirtyVertexRay, TriangleBvh};
use super::{LiveRayPick, Mesh, MeshKind, Vertex};

impl Mesh {
    /// Nearest triangle hit along a ray in mesh-local millimeters. Returns the triangle index and hit point; only hits in front of the origin are returned and `direction` need not be normalized. `keep` filters candidate hit points, returning `true` to accept one. Returns `None` when the mesh is not a triangle mesh, has no indices, `direction` has zero length, or no triangle passes `keep`.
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

    /// Nearest hit against live editor geometry; the picking tree must already be warm (`None` when it is not). Returns the triangle index and hit point. Returns `None` when the mesh is not a triangle mesh or has no indices, `query.vertices` is shorter than the mesh, `query.indices` is not whole triangles, or `query.direction` has zero length; corners past the index buffer or vertex slice are skipped. `keep` filters candidate hit points, returning `true` to accept one.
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

    /// Unit normal of `triangle` from live vertices and mesh indices, with the contract of [`Mesh::triangle_normal_local_with_geometry`].
    #[must_use]
    pub fn triangle_normal_local_with_vertices(
        &self,
        vertices: &[Vertex],
        triangle: usize,
    ) -> Option<Vec3> {
        self.triangle_normal_local_with_geometry(vertices, &self.indices, triangle)
    }

    /// Right-hand unit normal `(b - a) x (c - a)` of `triangle` in mesh-local coordinates; `None` when `vertices` is shorter than the mesh vertex count, `indices` is not whole triangles, the triangle ordinal or a corner index is out of range, the corner positions are not finite, or the corners are collinear.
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
