use std::sync::{Arc, OnceLock};

use glam::Vec3;

use crate::bbox::Aabb;

use super::principal_axis;
use super::{next_mesh_geometry_id, Mesh, Vertex};

impl Mesh {
    /// Rebuild from new geometry, keeping the name and, when the previous mesh
    /// or the new vertices carry UVs, its texture.
    ///
    /// Normals are repaired as by [`Mesh::new`]; bounds and the principal frame
    /// describe the new positions and no picking tree is carried over. `None`
    /// when `indices` is empty, is not a multiple of three, or names a vertex
    /// past `vertices`.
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
        mesh.has_uvs |= self.has_uvs;
        if mesh.has_uvs {
            if let Some(texture) = self.texture.as_ref() {
                mesh.set_texture(texture.clone());
            }
        }
        Some(mesh)
    }

    /// Copy with new positions and normals, keeping [`Mesh::topology_id`].
    ///
    /// Bounds and the principal frame are recomputed from `vertices`; a warm
    /// picking tree is refit and travels with the copy. `geometry_id` changes.
    /// `None` when `vertices` differs in length from the current one, whose
    /// order the indices assume.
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

    /// Copy with new positions and normals; bounds and picking caches start cold.
    ///
    /// The cached principal frame is copied from `self` unchanged, so it still
    /// describes the previous positions. `vertices` must match the current length
    /// and order.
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
