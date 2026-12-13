use super::principal_axis;
use super::{next_mesh_geometry_id, Mesh, Vertex};
use crate::bbox::Aabb;
use glam::Vec3;
use std::sync::{Arc, OnceLock};

impl Mesh {
    /// Build a mesh snapshot from the current sculpt geometry, including a
    /// changed triangle list. The snapshot keeps this mesh's name and copies the
    /// texture only when the rebuilt mesh has UVs; identities and caches are
    /// fresh.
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

    /// Return a copy with vertex positions and normals replaced by `vertices`,
    /// keeping [`Mesh::topology_id`] so a renderer that already streamed these
    /// positions skips a full re-upload.
    ///
    /// `vertices` must match the mesh's length and order, since the preserved id
    /// would otherwise misstate the buffer size. Indices, texture, name and the
    /// color/UV flags are unchanged; the bounding box and principal frame are
    /// recomputed so picking and the cut view stay correct.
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
        // Sculpt keeps triangle topology fixed. If this mesh is already
        // pick-warmed (the normal interactive path), refit its tree to the new
        // positions so the next stroke remains immediate instead of forcing a
        // full BVH rebuild after every committed stroke.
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

    /// A sculpt snapshot with no derived caches: no bounding box, no BVH.
    ///
    /// The principal frame is carried, not recomputed: it is a per-mesh
    /// global-shape signal, so a local bump leaves it close, and
    /// [`Mesh::principal_frame_cached`] has no fallback to rebuild one. A
    /// mirrored or re-oriented vertex set would carry a frame wrong by that
    /// transform, and degenerate geometry keeps a frame a recompute would
    /// refuse; neither is reachable from the sculpt session, the only caller.
    /// Keep for undo snapshots, which are usually dropped.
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
