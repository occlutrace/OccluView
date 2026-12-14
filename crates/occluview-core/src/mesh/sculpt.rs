use std::sync::{Arc, OnceLock};

use glam::Vec3;

use crate::bbox::Aabb;

use super::principal_axis;
use super::{next_mesh_geometry_id, Mesh, Vertex};

impl Mesh {
    /// Rebuild from new geometry with authored normals kept and fresh ids; keeps the name
    /// and, when the old or new mesh has UVs, the texture. `None` for empty or invalid indices.
    #[must_use]
    pub fn with_sculpted_geometry(&self, vertices: Vec<Vertex>, indices: Vec<u32>) -> Option<Self> {
        if indices.is_empty() {
            return None;
        }
        let mut mesh =
            Self::new_preserving_sculpt_normals(self.name.clone(), vertices, indices).ok()?;
        mesh.has_uvs |= self.has_uvs;
        if mesh.has_uvs {
            if let Some(texture) = self.texture.as_ref() {
                mesh.set_texture(texture.clone());
            }
        }
        Some(mesh)
    }

    /// Copy with new positions and normals, keeping [`Mesh::topology_id`] and minting a
    /// geometry id; recomputes bounds and the principal frame, refits a warm picking tree; `None` on a length mismatch.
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

    /// Copy with new positions and normals, keeping [`Mesh::topology_id`] and minting a
    /// geometry id; bounds and picking tree start cold and the copied principal frame describes the old positions. `None` on a length mismatch.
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

#[cfg(test)]
mod tests;
