//! Streaming mesh builder with geometry growth budget enforcement.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use glam::Vec3;

use super::{Mesh, Vertex};
use crate::error::CoreError;

/// Builder for a [`Mesh`], for loaders that stream vertices and indices.
#[derive(Default, Debug)]
pub struct MeshBuilder {
    name: Option<String>,
    mm_per_unit: Option<f32>,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    force_point_cloud: bool,
    uvs_declared: bool,
    mesh_byte_budget: Option<u64>,
    outgrew_source: bool,
}

const BYTES_PER_VERTEX: u64 = 36;

const BYTES_PER_INDEX: u64 = 4;

impl MeshBuilder {
    /// Geometry budget in bytes per source byte; over-budget pushes are dropped and finalization
    /// fails.
    pub const MAX_GEOMETRY_BYTES_PER_INPUT_BYTE: u64 = 12;

    /// Empty builder, no byte budget.
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Produce a point cloud, ignoring pushed indices in the built mesh; pushed indices still count
    /// against the budget.
    #[inline]
    #[must_use]
    pub const fn as_point_cloud(mut self) -> Self {
        self.force_point_cloud = true;
        self
    }

    /// Mark the source as supplying texture coordinates, even an all-zero channel.
    pub fn mark_texture_coordinates(&mut self) {
        self.uvs_declared = true;
    }

    /// State the unit of the pushed positions; millimeters unless set.
    #[must_use]
    pub const fn with_millimeters_per_unit(mut self, mm_per_unit: f32) -> Self {
        self.mm_per_unit = Some(mm_per_unit);
        self
    }

    /// Name the mesh reported by [`Mesh::name`], replacing any earlier name.
    #[inline]
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the byte budget to `input_bytes * MAX_GEOMETRY_BYTES_PER_INPUT_BYTE`; over-budget pushes
    /// are dropped and finalization fails.
    #[inline]
    #[must_use]
    pub const fn from_input_of(mut self, input_bytes: usize) -> Self {
        self.mesh_byte_budget =
            Some((input_bytes as u64).saturating_mul(Self::MAX_GEOMETRY_BYTES_PER_INPUT_BYTE));
        self
    }

    fn within_budget(&self, extra_bytes: u64) -> bool {
        let Some(budget) = self.mesh_byte_budget else {
            return true;
        };
        self.mesh_bytes().saturating_add(extra_bytes) <= budget
    }

    fn mesh_bytes(&self) -> u64 {
        (self.vertices.len() as u64).saturating_mul(BYTES_PER_VERTEX)
            + (self.indices.len() as u64).saturating_mul(BYTES_PER_INDEX)
    }

    /// Reserve capacity; not charged against the byte budget, so the caller must bound the counts.
    #[inline]
    #[must_use]
    pub fn reserve(mut self, vertices: usize, indices: usize) -> Self {
        self.vertices.reserve(vertices);
        self.indices.reserve(indices);
        self
    }

    /// Push a vertex and return its index; over budget it is dropped and the last index returned
    /// (0 when empty).
    #[inline]
    pub fn push_vertex(&mut self, v: Vertex) -> u32 {
        if !self.within_budget(BYTES_PER_VERTEX) {
            self.outgrew_source = true;
            return u32::try_from(self.vertices.len().saturating_sub(1)).unwrap_or(u32::MAX);
        }
        let idx = u32::try_from(self.vertices.len()).unwrap_or(u32::MAX);
        self.vertices.push(v);
        idx
    }

    /// Assign per-corner UVs, splitting vertices that need several; a length mismatch or an
    /// out-of-range index leaves the builder unchanged. Copies created for a seam count against the
    /// byte budget like pushed vertices.
    pub fn set_corner_uvs(&mut self, uvs: &[[f32; 2]]) {
        // `-0.0` and `0.0` are one coordinate; others compare by bits.
        let key = |uv: [f32; 2]| uv.map(|value| if value == 0.0 { 0 } else { value.to_bits() });
        if uvs.len() != self.indices.len() {
            return;
        }
        let vertex_count = self.vertices.len();
        if self.indices.iter().any(|&index| {
            usize::try_from(index)
                .ok()
                .is_none_or(|at| at >= vertex_count)
        }) {
            return;
        }
        self.uvs_declared |= !uvs.is_empty();
        let mut first: Vec<Option<[u32; 2]>> = vec![None; vertex_count];
        let mut copies: HashMap<(u32, [u32; 2]), u32> = HashMap::new();
        for (corner, uv) in uvs.iter().enumerate() {
            let Some(&vertex) = self.indices.get(corner) else {
                break;
            };
            let Some(at) = usize::try_from(vertex).ok() else {
                continue;
            };
            let slot = &mut first[at];
            let wanted = key(*uv);
            match *slot {
                None => {
                    *slot = Some(wanted);
                    if let Some(own) = self.vertices.get_mut(at) {
                        own.uv = *uv;
                    }
                }
                Some(held) if held == wanted => {}
                Some(_) => {
                    let copy = match copies.entry((vertex, wanted)) {
                        Entry::Occupied(known) => *known.get(),
                        Entry::Vacant(room) => {
                            let source = self.vertices.get(at).copied();
                            let Some(mut duplicate) = source else {
                                continue;
                            };
                            duplicate.uv = *uv;
                            *room.insert(self.push_vertex(duplicate))
                        }
                    };
                    if let Some(index) = self.indices.get_mut(corner) {
                        *index = copy;
                    }
                }
            }
        }
    }

    /// Position of a vertex pushed earlier, `None` when the index is out of range or the vertex
    /// was dropped over budget.
    #[inline]
    #[must_use]
    pub fn vertex_position(&self, index: u32) -> Option<Vec3> {
        self.vertices
            .get(index as usize)
            .map(|vertex| Vec3::from_array(vertex.position))
    }

    /// Append one triangle; over the byte budget it is dropped and finalization fails.
    #[inline]
    pub fn push_triangle(&mut self, a: u32, b: u32, c: u32) {
        if !self.within_budget(BYTES_PER_INDEX * 3) {
            self.outgrew_source = true;
            return;
        }
        self.indices.extend_from_slice(&[a, b, c]);
    }

    fn finish(
        self,
        build: impl FnOnce(Option<String>, Vec<Vertex>, Vec<u32>) -> Result<Mesh, CoreError>,
    ) -> Result<Mesh, CoreError> {
        if let Some(error) = self.outgrew_error() {
            return Err(error);
        }
        let mut mesh = if self.force_point_cloud {
            let mut mesh = Mesh::point_cloud(self.name, self.vertices);
            mesh.mm_per_unit = self.mm_per_unit.unwrap_or(1.0);
            mesh
        } else {
            build(self.name, self.vertices, self.indices)?
        };
        if self.uvs_declared {
            mesh.declare_uvs();
        }
        Ok(mesh)
    }

    fn outgrew_error(&self) -> Option<CoreError> {
        self.outgrew_source
            .then(|| CoreError::MeshOutgrewItsSource {
                mesh_bytes: self.mesh_bytes(),
                input_bytes: self.mesh_byte_budget.unwrap_or(0)
                    / Self::MAX_GEOMETRY_BYTES_PER_INPUT_BYTE,
            })
    }

    /// Finalize into a [`Mesh`]; point-cloud builders ignore pushed indices, triangle builders
    /// validate them.
    ///
    /// # Errors
    /// [`CoreError::MeshOutgrewItsSource`] over budget, or an error from [`Mesh::new`].
    pub fn build(self) -> Result<Mesh, CoreError> {
        let mm_per_unit = self.mm_per_unit.unwrap_or(1.0);
        self.finish(move |name, vertices, indices| {
            Mesh::new_in_unit(mm_per_unit, name, vertices, indices)
        })
    }

    /// Finalize for rendering rather than editing; point-cloud builders ignore pushed indices and
    /// triangle builders use preview normal handling.
    ///
    /// # Errors
    /// [`CoreError::MeshOutgrewItsSource`] over budget, or an error from [`Mesh::new_for_preview`].
    pub fn build_for_preview(self) -> Result<Mesh, CoreError> {
        let mm_per_unit = self.mm_per_unit.unwrap_or(1.0);
        self.finish(Mesh::new_for_preview).map(|mut mesh| {
            mesh.mm_per_unit = mm_per_unit;
            mesh
        })
    }
}

#[cfg(test)]
mod tests;
