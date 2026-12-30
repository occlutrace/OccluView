//! Sculpted mesh reconstruction keeping topology and textures while assigning fresh geometry ids.

use std::sync::{Arc, OnceLock};

use rayon::prelude::*;

use super::{Mesh, Vertex, bbox_of_vertices, next_mesh_geometry_id, principal_frame_of_vertices};

impl Mesh {
    /// Rebuild from new geometry with authored normals kept and fresh ids; keeps the name,
    /// the unit, the UV flag, and the texture when UVs are present.
    #[must_use]
    pub fn with_sculpted_geometry(&self, vertices: Vec<Vertex>, indices: Vec<u32>) -> Option<Self> {
        if indices.is_empty() {
            return None;
        }
        let mut mesh =
            Self::new_preserving_sculpt_normals(self.name.clone(), vertices, indices).ok()?;
        mesh.inherit_unit(self);
        mesh.has_uvs |= self.has_uvs;
        mesh.uvs_declared = self.uvs_declared;
        if mesh.has_uvs
            && let Some(texture) = self.texture.as_ref()
        {
            mesh.set_texture(texture.clone());
        }
        Some(mesh)
    }

    /// Copy with new positions and normals, keeping [`Mesh::topology_id`] and a fresh geometry id;
    /// recomputes bounds and the principal frame.
    #[must_use]
    pub fn with_sculpted_vertices(&self, vertices: Vec<Vertex>) -> Option<Self> {
        if vertices.len() != self.vertices.len() {
            return None;
        }
        let cached_bbox = Arc::new(OnceLock::from(bbox_of_vertices(&vertices)));
        let cached_principal_frame = principal_frame_of_vertices(&vertices);
        let bvh = Arc::new(OnceLock::new());
        if let Some(previous) = self.bvh.get() {
            let mut refit = previous.clone();
            refit.refit(&vertices, &self.indices);
            // The OnceLock is fresh, so its first set cannot fail.
            drop(bvh.set(refit));
        }
        Some(Self {
            name: self.name.clone(),
            vertices,
            indices: self.indices.par_iter().copied().collect(),
            has_vertex_colors: self.has_vertex_colors,
            has_uvs: self.has_uvs,
            uvs_declared: self.uvs_declared,
            kind: self.kind,
            mm_per_unit: self.mm_per_unit,
            texture: self.texture.clone(),
            cached_bbox,
            cached_principal_frame: Arc::new(OnceLock::from(cached_principal_frame)),
            topology_id: self.topology_id,
            geometry_id: next_mesh_geometry_id(),
            sample_unit: self.sample_unit,
            bvh,
        })
    }

    /// Copy with new positions and normals without recomputing caches; keeps the cached
    /// principal frame, while bounds and picking tree start cold.
    #[must_use]
    pub fn with_sculpted_vertices_uncached(&self, vertices: Vec<Vertex>) -> Option<Self> {
        if vertices.len() != self.vertices.len() {
            return None;
        }
        Some(Self {
            name: self.name.clone(),
            vertices,
            indices: self.indices.par_iter().copied().collect(),
            has_vertex_colors: self.has_vertex_colors,
            has_uvs: self.has_uvs,
            uvs_declared: self.uvs_declared,
            kind: self.kind,
            mm_per_unit: self.mm_per_unit,
            texture: self.texture.clone(),
            cached_bbox: Arc::new(OnceLock::new()),
            // The frame of the mesh before the stroke, when that mesh has one.
            cached_principal_frame: Arc::new(
                self.cached_principal_frame
                    .get()
                    .map_or_else(OnceLock::new, |frame| OnceLock::from(*frame)),
            ),
            topology_id: self.topology_id,
            geometry_id: next_mesh_geometry_id(),
            sample_unit: self.sample_unit,
            bvh: Arc::new(OnceLock::new()),
        })
    }
}

#[cfg(test)]
mod tests;
