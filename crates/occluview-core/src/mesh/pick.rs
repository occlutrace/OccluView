//! Mesh-local ray picking, triangle normals and lazy BVH setup.

use glam::{DVec3, Vec3};

use super::bvh::{DirtyVertexRay, PickRay, TriangleBvh};
use super::{LiveRayPick, Mesh, MeshKind, Vertex};

impl Mesh {
    /// Nearest triangle hit along a ray in mesh-local millimeters; `None` if not a triangle mesh,
    /// no indices, or no hit passes `keep`.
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
        bvh.pick(
            PickRay {
                vertices: &self.vertices,
                indices: &self.indices,
                origin,
                direction,
            },
            keep,
        )
        .map(|hit| (hit.triangle_index, hit.point))
    }

    /// Nearest hit against live editor geometry; requires a warm picking tree and returns `None`
    /// on invalid or short geometry.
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

    /// Unit normal of `triangle` from live vertices and mesh indices.
    #[must_use]
    pub fn triangle_normal_local_with_vertices(
        &self,
        vertices: &[Vertex],
        triangle: usize,
    ) -> Option<Vec3> {
        self.triangle_normal_local_with_geometry(vertices, &self.indices, triangle)
    }

    /// Right-hand unit normal `(b - a) x (c - a)` of `triangle` in mesh-local coordinates; `None`
    /// on invalid indices, non-finite positions, or collinear corners.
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
        let a = DVec3::from_array(
            vertices
                .get(usize::try_from(*a).ok()?)?
                .position
                .map(f64::from),
        );
        let b = DVec3::from_array(
            vertices
                .get(usize::try_from(*b).ok()?)?
                .position
                .map(f64::from),
        );
        let c = DVec3::from_array(
            vertices
                .get(usize::try_from(*c).ok()?)?
                .position
                .map(f64::from),
        );
        let normal = (b - a).cross(c - a).try_normalize()?.as_vec3();
        (normal.length_squared() > f32::EPSILON && normal.is_finite()).then_some(normal)
    }

    /// Build the picking BVH now.
    pub fn warm_bvh(&self) {
        if self.kind == MeshKind::TriangleMesh && !self.indices.is_empty() {
            self.bvh
                .get_or_init(|| TriangleBvh::build(&self.vertices, &self.indices));
        }
    }

    /// Whether the picking BVH is built.
    #[inline]
    #[must_use]
    pub fn bvh_is_ready(&self) -> bool {
        self.bvh.get().is_some()
    }
}

#[cfg(test)]
mod tests;
