use super::principal_axis;
use super::{next_mesh_geometry_id, Mesh, Vertex};
use crate::bbox::Aabb;
use glam::Vec3;
use std::sync::{Arc, OnceLock};

impl Mesh {
    /// Rebuild the mesh from new geometry, keeping the name. Returns `None` for an
    /// empty triangle list or an out-of-range index; the texture is copied only
    /// when the result has UVs.
    #[must_use]
    pub fn with_sculpted_geometry(&self, vertices: Vec<Vertex>, indices: Vec<u32>) -> Option<Self> {
        if indices.is_empty()
            || !indices.len().is_multiple_of(3)
            || indices
                .iter()
                .any(|&index| index as usize >= vertices.len())
        {
            return None;
        }
        let mut mesh = Self::new(self.name.clone(), vertices, indices).ok()?;
        if mesh.has_uvs {
            if let Some(texture) = self.texture.as_ref() {
                mesh.set_texture(texture.clone());
            }
        }
        Some(mesh)
    }

    /// Copy with new vertex positions and normals, keeping [`Mesh::topology_id`]
    /// so an already-streamed buffer is reused. `vertices` must match the current
    /// length and order; the bounding box and principal frame are recomputed.
    #[must_use]
    pub fn with_sculpted_vertices(&self, vertices: Vec<Vertex>) -> Option<Self> {
        if vertices.len() != self.vertices.len() {
            return None;
        }
        let cached_bbox = Arc::new(OnceLock::from(Aabb::enclose_points(
            vertices.iter().map(|v| Vec3::from_array(v.position)),
        )));
        let cached_principal_frame =
            principal_axis::principal_frame(vertices.iter().map(|v| Vec3::from_array(v.position)));
        // Refit a warm BVH so the next stroke stays immediate.
        let bvh = Arc::new(OnceLock::new());
        if let Some(previous) = self.bvh.get() {
            let mut refit = previous.clone();
            refit.refit(&vertices, &self.indices);
            let _ = bvh.set(refit);
        }
        Some(Self {
            name: self.name.clone(),
            vertices,
            indices: self.indices.clone(),
            has_vertex_colors: self.has_vertex_colors,
            has_uvs: self.has_uvs,
            kind: self.kind,
            texture: self.texture.clone(),
            cached_bbox,
            cached_principal_frame,
            topology_id: self.topology_id,
            geometry_id: next_mesh_geometry_id(),
            bvh,
        })
    }

    /// Sculpt snapshot with no bounding box or BVH. The principal frame is carried
    /// rather than recomputed; for undo snapshots, which are usually dropped.
    #[must_use]
    pub fn with_sculpted_vertices_uncached(&self, vertices: Vec<Vertex>) -> Option<Self> {
        if vertices.len() != self.vertices.len() {
            return None;
        }
        Some(Self {
            name: self.name.clone(),
            vertices,
            indices: self.indices.clone(),
            has_vertex_colors: self.has_vertex_colors,
            has_uvs: self.has_uvs,
            kind: self.kind,
            texture: self.texture.clone(),
            cached_bbox: Arc::new(OnceLock::new()),
            cached_principal_frame: self.cached_principal_frame,
            topology_id: self.topology_id,
            geometry_id: next_mesh_geometry_id(),
            bvh: Arc::new(OnceLock::new()),
        })
    }
}
