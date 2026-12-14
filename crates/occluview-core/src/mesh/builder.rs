use super::{Mesh, Vertex};
use crate::error::CoreError;

/// Builder for a [`Mesh`], for loaders that stream vertices and indices.
#[derive(Default, Debug)]
pub struct MeshBuilder {
    name: Option<String>,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    force_point_cloud: bool,
    uvs_declared: bool,
    mesh_byte_budget: Option<u64>,
    outgrew_source: bool,
}

/// Bytes charged per pushed vertex; must equal size_of::<Vertex>().
const BYTES_PER_VERTEX: u64 = 36;

/// Bytes charged per pushed index; must equal size_of::<u32>().
const BYTES_PER_INDEX: u64 = 4;

impl MeshBuilder {
    /// Geometry budget per source byte applied by [`Self::from_input_of`]; a mesh
    /// that exceeds it fails with [`CoreError::MeshOutgrewItsSource`].
    pub const MAX_GEOMETRY_BYTES_PER_INPUT_BYTE: u64 = 12;

    /// Create an empty builder with no byte budget.
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Configure the builder to produce a point cloud, ignoring any pushed indices.
    #[inline]
    #[must_use]
    pub const fn as_point_cloud(mut self) -> Self {
        self.force_point_cloud = true;
        self
    }

    /// Record that the source supplies texture coordinates, including an all-zero channel.
    pub fn mark_texture_coordinates(&mut self) {
        self.uvs_declared = true;
    }

    /// Name the mesh produced by [`Self::build`] or [`Self::build_for_preview`].
    #[inline]
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Bound the geometry by the source size; over-budget pushes are dropped and
    /// finalization fails.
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

    /// Reserve space for `vertices` vertices and `indices` indices. The reservation
    /// is not charged against the budget set by [`Self::from_input_of`]; a caller
    /// that derives the counts from file data must bound them itself.
    #[inline]
    #[must_use]
    pub fn reserve(mut self, vertices: usize, indices: usize) -> Self {
        self.vertices.reserve(vertices);
        self.indices.reserve(indices);
        self
    }

    /// Push a vertex and return its index. Over budget the vertex is dropped, the
    /// last stored index is returned (0 when none is stored), and finalization fails.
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

    /// Assign texture coordinates per face corner, splitting vertices where one
    /// position needs several coordinates and marking the mesh as UV-mapped.
    /// Does nothing when `uvs.len()` differs from the index count.
    pub fn set_corner_uvs(&mut self, uvs: &[[f32; 2]]) {
        use std::collections::hash_map::Entry;
        use std::collections::HashMap;

        // `-0.0` and `0.0` are one coordinate; every other value compares by bits.
        let key = |uv: [f32; 2]| uv.map(|value| if value == 0.0 { 0 } else { value.to_bits() });
        if uvs.len() != self.indices.len() {
            return;
        }
        self.uvs_declared |= !uvs.is_empty();
        let mut first: Vec<Option<[u32; 2]>> = vec![None; self.vertices.len()];
        let mut copies: HashMap<(u32, [u32; 2]), u32> = HashMap::new();
        for (corner, uv) in uvs.iter().enumerate() {
            let Some(&vertex) = self.indices.get(corner) else {
                break;
            };
            let Some(at) = usize::try_from(vertex).ok() else {
                continue;
            };
            let Some(slot) = first.get_mut(at) else {
                // A vertex index the builder did not produce; `build` and
                // `build_for_preview` refuse it.
                continue;
            };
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
            Mesh::point_cloud(self.name, self.vertices)
        } else {
            build(self.name, self.vertices, self.indices)?
        };
        mesh.has_uvs |= self.uvs_declared;
        Ok(mesh)
    }

    fn outgrew_error(&self) -> Option<CoreError> {
        self.outgrew_source.then(|| CoreError::MeshOutgrewItsSource {
            mesh_bytes: self.mesh_bytes(),
            input_bytes: self.mesh_byte_budget.unwrap_or(0)
                / Self::MAX_GEOMETRY_BYTES_PER_INPUT_BYTE,
        })
    }

    /// Finalize into a [`Mesh`], validating indices. Errors are those of [`Mesh::new`].
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::MeshOutgrewItsSource`] if a push exceeded the byte budget,
    /// or an error from [`Mesh::new`] for invalid indices.
    pub fn build(self) -> Result<Mesh, CoreError> {
        self.finish(Mesh::new)
    }

    /// Finalize for rendering rather than editing; errors are those of [`Mesh::new_for_preview`].
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::MeshOutgrewItsSource`] if a push exceeded the byte budget,
    /// or an error from [`Mesh::new_for_preview`] for invalid indices.
    pub fn build_for_preview(self) -> Result<Mesh, CoreError> {
        self.finish(Mesh::new_for_preview)
    }
}

#[cfg(test)]
mod tests;
