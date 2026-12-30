//! Repair topology of a textured mesh: vertices that differ only by UV act as one, so a
//! texture seam is neither a rim nor a component border, and every corner keeps its UV.

use super::RepairOptions;
use super::weld::surface_representatives;
use crate::topology::analysis::edge_incidence;
use crate::{EditVertex, MeshEditBuffers, MeshEditError};

/// Corner of a generated vertex that has no textured source.
const NO_SOURCE: u32 = u32::MAX;

/// The welded mesh indexed by surface point, with the textured vertex of each corner.
pub(super) struct Surface {
    /// Vertex table of the textured mesh plus appended splits and fills; `indices` name one
    /// representative per surface point.
    pub(super) mesh: MeshEditBuffers,
    textured: Vec<EditVertex>,
    /// Index into `textured` for each entry of `mesh.indices`.
    corners: Vec<u32>,
    has_seams: bool,
}

impl Surface {
    pub(super) fn new(textured: MeshEditBuffers, options: &RepairOptions) -> Self {
        let representatives = surface_representatives(
            &textured.vertices,
            options.weld_epsilon,
            options.exact_weld_only,
        );
        let corners = textured.indices.clone();
        let mut mesh = textured;
        let mut has_seams = false;
        if let Some(representatives) = representatives {
            for index in &mut mesh.indices {
                let representative = representatives[*index as usize];
                has_seams |= representative != *index;
                *index = representative;
            }
        }
        Self {
            textured: mesh.vertices.clone(),
            mesh,
            corners,
            has_seams,
        }
    }

    /// Keep the flagged triangles, in order.
    pub(super) fn retain_triangles(&mut self, keep: &[bool]) {
        retain(&mut self.mesh.indices, keep);
        retain(&mut self.corners, keep);
    }

    pub(super) fn reverse_triangle(&mut self, triangle: usize) {
        self.mesh.indices.swap(triangle * 3 + 1, triangle * 3 + 2);
        self.corners.swap(triangle * 3 + 1, triangle * 3 + 2);
    }

    /// Give every rim vertex the UV of the face that owns its rim edge, so generated cap
    /// vertices blend the UVs of the chart around the hole.
    pub(super) fn carry_rim_uvs(&mut self) {
        if !self.has_seams {
            return;
        }
        for (vertex, corner) in self.rim_corners() {
            self.mesh.vertices[vertex as usize].uv = self.textured[corner as usize].uv;
        }
    }

    /// Take over a filled mesh whose first triangles are the ones `keep` flags and whose
    /// remaining triangles are caps.
    pub(super) fn accept_fill(&mut self, filled: MeshEditBuffers, keep: Option<&[bool]>) {
        if let Some(keep) = keep {
            retain(&mut self.corners, keep);
        }
        let kept = self.corners.len();
        let cap_indices = filled.indices[kept..].to_vec();
        self.mesh = filled;
        self.mesh.indices.truncate(kept);

        let mut corner_of: Vec<u32> = (0..=u32::MAX).take(self.textured.len()).collect();
        corner_of.resize(self.mesh.vertices.len(), NO_SOURCE);
        for (&vertex, &corner) in self.mesh.indices.iter().zip(&self.corners) {
            corner_of[vertex as usize] = corner;
        }
        if self.has_seams && !cap_indices.is_empty() {
            for (vertex, corner) in self.rim_corners() {
                corner_of[vertex as usize] = corner;
            }
        }
        self.corners
            .extend(cap_indices.iter().map(|&index| corner_of[index as usize]));
        self.mesh.indices.extend(cap_indices);
    }

    /// The mesh with one vertex per surface point and textured vertex; textured vertices keep
    /// their indices, split copies and generated vertices follow.
    ///
    /// # Errors
    /// [`MeshEditError::MalformedMesh`] when the vertex count exceeds `u32::MAX`.
    pub(super) fn into_textured_mesh(self) -> Result<MeshEditBuffers, MeshEditError> {
        let Self {
            mut mesh,
            textured,
            corners,
            ..
        } = self;
        let source_count = textured.len();
        let mut used = vec![false; source_count];
        let mut added: Vec<(u32, u32)> = Vec::new();
        for (&vertex, &corner) in mesh.indices.iter().zip(&corners) {
            if (vertex as usize) < source_count {
                used[corner as usize] = true;
            } else {
                added.push((vertex, corner));
            }
        }
        added.sort_unstable();
        added.dedup();

        let mut vertices = textured;
        let mut output_of = Vec::with_capacity(added.len());
        for &(vertex, corner) in &added {
            // A seam twin that only the split fan uses already is a vertex of its own.
            if let Some(used) = used.get_mut(corner as usize)
                && !std::mem::replace(used, true)
            {
                output_of.push(corner);
                continue;
            }
            output_of.push(u32::try_from(vertices.len()).map_err(|_| {
                MeshEditError::MalformedMesh {
                    reason: "repaired vertex count exceeds u32::MAX".to_string(),
                }
            })?);
            let source = vertices.get(corner as usize).copied();
            vertices.push(source.unwrap_or(mesh.vertices[vertex as usize]));
        }

        for (index, corner) in mesh.indices.iter_mut().zip(corners) {
            *index = if (*index as usize) < source_count {
                corner
            } else {
                added
                    .binary_search(&(*index, corner))
                    .map_or(corner, |at| output_of[at])
            };
        }
        mesh.vertices = vertices;
        Ok(mesh)
    }

    /// Start vertex of every rim edge with the textured corner of the face that owns it.
    fn rim_corners(&self) -> Vec<(u32, u32)> {
        let incidence = edge_incidence(&self.mesh.indices);
        incidence
            .chunk_by(|a, b| a.0 == b.0)
            .filter_map(|faces| match faces {
                &[((a, b), triangle)] => (triangle * 3..triangle * 3 + 3).find_map(|slot| {
                    let next = if slot % 3 == 2 { slot - 2 } else { slot + 1 };
                    let (from, to) = (self.mesh.indices[slot], self.mesh.indices[next]);
                    ((from.min(to), from.max(to)) == (a, b)).then_some((from, self.corners[slot]))
                }),
                _ => None,
            })
            .collect()
    }
}

fn retain(indices: &mut Vec<u32>, keep: &[bool]) {
    let mut slot = 0;
    indices.retain(|_| {
        let kept = keep[slot / 3];
        slot += 1;
        kept
    });
}
