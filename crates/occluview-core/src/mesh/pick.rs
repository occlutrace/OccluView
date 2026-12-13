use super::bvh::{DirtyVertexRay, TriangleBvh};
use super::{LiveRayPick, Mesh, MeshKind, Vertex};
use glam::Vec3;

impl Mesh {
    /// Nearest triangle hit of a mesh-local ray, using a lazily built BVH cached
    /// on first use.
    ///
    /// `keep` filters candidate points in mesh-local space. Returns the nearest
    /// survivor as `(triangle_index, local_point)`, or `None` for a point cloud,
    /// an empty mesh, or a miss.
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

    /// Pick against a live vertex array from an interactive editor, reusing the
    /// cached tree for unchanged slots and testing `dirty_triangles` directly.
    ///
    /// Returns `None` when the tree is cold (see [`Mesh::warm_bvh`]) or the live
    /// arrays are malformed; the call never builds the tree, so it is safe on a
    /// UI path.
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

    /// Return a triangle's geometric normal from a live vertex array. The array
    /// must be at least as long as this mesh's own; malformed indices fail
    /// closed instead of panicking in a cursor/render helper.
    #[must_use]
    pub fn triangle_normal_local_with_vertices(
        &self,
        vertices: &[Vertex],
        triangle: usize,
    ) -> Option<Vec3> {
        self.triangle_normal_local_with_geometry(vertices, &self.indices, triangle)
    }

    /// Return a triangle normal from live vertices and indices whose topology
    /// may include appended or rewired rows.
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

    /// Force the picking BVH to build now (e.g. on a background thread when a
    /// tool arms), so the first interactive pick doesn't pay the build on the UI
    /// thread. The BVH is shared via `Arc<OnceLock>`, so warming it here makes
    /// the first pick on every clone of this mesh instant.
    pub fn warm_bvh(&self) {
        if self.kind == MeshKind::TriangleMesh && !self.indices.is_empty() {
            self.bvh
                .get_or_init(|| TriangleBvh::build(&self.vertices, &self.indices));
        }
    }

    /// Non-blocking readiness check for interactive callers. A cold pick may
    /// build a scan-sized BVH synchronously, so UI code checks this before
    /// entering the picking path and lets a worker warm it first.
    #[inline]
    #[must_use]
    pub fn bvh_is_ready(&self) -> bool {
        self.bvh.get().is_some()
    }
}
