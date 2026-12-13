use glam::Vec3;

use super::bvh::{DirtyVertexRay, TriangleBvh};
use super::{LiveRayPick, Mesh, MeshKind, Vertex};

impl Mesh {
    /// Nearest triangle hit along a mesh-local ray, filtered by `keep`.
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

    /// Nearest hit against live editor vertices; never builds the BVH.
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
        bvh.pick_with_dirty_vertices(
            DirtyVertexRay {
                vertices: query.vertices,
                indices,
                query,
            },
            keep,
        )
        .map(|hit| (hit.triangle_index, hit.point))
    }

    /// Unit normal of `triangle` using live vertices and the mesh indices; `None` if
    /// the vertices are short, the index count is not a multiple of three, or the
    /// triangle is degenerate.
    #[must_use]
    pub fn triangle_normal_local_with_vertices(
        &self,
        vertices: &[Vertex],
        triangle: usize,
    ) -> Option<Vec3> {
        self.triangle_normal_local_with_geometry(vertices, &self.indices, triangle)
    }

    /// Unit normal of `triangle` from the given vertices and indices; `None` if the
    /// geometry is short or malformed, the triangle is out of range, or it is degenerate.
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
