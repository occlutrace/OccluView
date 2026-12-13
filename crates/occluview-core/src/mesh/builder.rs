use super::{Mesh, Vertex};
use crate::error::CoreError;

/// Builder for a [`Mesh`]. Useful when a loader streams vertices/indices.
#[derive(Default, Debug)]
pub struct MeshBuilder {
    name: Option<String>,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    /// If true, `build()` produces a [`crate::MeshKind::PointCloud`] regardless of
    /// indices. Set by loaders that know there is no face element.
    force_point_cloud: bool,
    uvs_declared: bool,
    /// Bytes of geometry this builder may hold, from the size of the file the
    /// reader was handed. `None` for callers that build a mesh from nothing.
    mesh_byte_budget: Option<u64>,
    outgrew_source: bool,
}

/// Bytes charged per vertex when enforcing the input budget (`Vertex` is 36
/// bytes).
const BYTES_PER_VERTEX: u64 = 36;
/// Bytes charged per index when enforcing the input budget (`u32`).
const BYTES_PER_INDEX: u64 = 4;

impl MeshBuilder {
    /// Largest ratio of geometry bytes to input bytes a reader may build: 12.
    ///
    /// The densest encoding a scanner writes, a text OBJ, reaches 3.2.
    pub const MAX_GEOMETRY_BYTES_PER_INPUT_BYTE: u64 = 12;

    /// Construct an empty builder.
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark the result as a point cloud (no triangle connectivity).
    /// Loaders call this when the source format declares vertices but no faces.
    #[inline]
    #[must_use]
    pub const fn as_point_cloud(mut self) -> Self {
        self.force_point_cloud = true;
        self
    }

    /// Record that the source supplies texture coordinates, including an
    /// all-zero coordinate channel. Zero is a valid atlas location.
    pub fn mark_texture_coordinates(&mut self) {
        self.uvs_declared = true;
    }

    /// Set the optional name.
    #[inline]
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Bound the geometry by the size of the file it is being read from.
    ///
    /// Over-budget pushes are dropped and `build` returns
    /// [`CoreError::MeshOutgrewItsSource`], so a hostile file cannot abort the
    /// process through an allocation failure.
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

    /// Reserve space for `n` vertices and `i` indices.
    #[inline]
    #[must_use]
    pub fn reserve(mut self, vertices: usize, indices: usize) -> Self {
        self.vertices.reserve(vertices);
        self.indices.reserve(indices);
        self
    }

    /// Push a vertex; returns its index.
    ///
    /// Over budget the vertex is dropped and the result is not a new index;
    /// [`MeshBuilder::build`] then reports the failure.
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

    /// Give every face corner its own texture coordinate.
    ///
    /// `uvs` holds one coordinate per index, in index order. A vertex whose
    /// corners agree keeps its slot; one whose corners disagree (a texture
    /// seam) is copied once per distinct coordinate, so the surface keeps its
    /// exact shape and only the vertex table grows. A list whose length differs
    /// from the current index count is ignored.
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
            let Some(slot) = usize::try_from(vertex)
                .ok()
                .and_then(|at| first.get_mut(at))
            else {
                // An index the builder never produced: `Mesh::new` refuses it.
                continue;
            };
            let wanted = key(*uv);
            match *slot {
                None => {
                    *slot = Some(wanted);
                    if let Some(own) = usize::try_from(vertex)
                        .ok()
                        .and_then(|at| self.vertices.get_mut(at))
                    {
                        own.uv = *uv;
                    }
                }
                Some(held) if held == wanted => {}
                Some(_) => {
                    let copy = match copies.entry((vertex, wanted)) {
                        Entry::Occupied(known) => *known.get(),
                        Entry::Vacant(room) => {
                            let source = usize::try_from(vertex)
                                .ok()
                                .and_then(|at| self.vertices.get(at))
                                .copied();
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

    /// Push a triangle by vertex indices.
    #[inline]
    pub fn push_triangle(&mut self, a: u32, b: u32, c: u32) {
        if !self.within_budget(BYTES_PER_INDEX * 3) {
            self.outgrew_source = true;
            return;
        }
        self.indices.extend_from_slice(&[a, b, c]);
    }

    /// Finalize into a [`Mesh`], validating indices.
    ///
    /// # Errors
    /// See [`Mesh::new`].
    pub fn build(self) -> Result<Mesh, CoreError> {
        if self.outgrew_source {
            return Err(CoreError::MeshOutgrewItsSource {
                mesh_bytes: self.mesh_bytes(),
                input_bytes: self.mesh_byte_budget.unwrap_or(0)
                    / Self::MAX_GEOMETRY_BYTES_PER_INPUT_BYTE,
            });
        }
        let mut mesh = if self.force_point_cloud {
            Mesh::point_cloud(self.name, self.vertices)
        } else {
            Mesh::new(self.name, self.vertices, self.indices)?
        };
        mesh.has_uvs |= self.uvs_declared;
        Ok(mesh)
    }

    /// Finalize into a mesh meant for an image rather than for editing.
    ///
    /// See [`Mesh::new_for_preview`] for what is skipped.
    ///
    /// # Errors
    /// See [`Mesh::new_for_preview`].
    pub fn build_for_preview(self) -> Result<Mesh, CoreError> {
        if self.outgrew_source {
            return Err(CoreError::MeshOutgrewItsSource {
                mesh_bytes: self.mesh_bytes(),
                input_bytes: self.mesh_byte_budget.unwrap_or(0)
                    / Self::MAX_GEOMETRY_BYTES_PER_INPUT_BYTE,
            });
        }
        let mut mesh = if self.force_point_cloud {
            Mesh::point_cloud(self.name, self.vertices)
        } else {
            Mesh::new_for_preview(self.name, self.vertices, self.indices)?
        };
        mesh.has_uvs |= self.uvs_declared;
        Ok(mesh)
    }
}

#[cfg(test)]
mod tests;
