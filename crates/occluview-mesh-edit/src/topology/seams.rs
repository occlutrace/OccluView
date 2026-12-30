//! Surface topology of a textured mesh for Repair and Close Holes: vertices that differ only by
//! UV act as one, so a texture seam is neither a rim nor a component border, and every corner
//! keeps its UV.

use glam::Vec3;

use crate::topology::analysis::edge_incidence;
use crate::{EditVertex, MeshEditBuffers, MeshEditError};

/// Corner of a generated vertex that has no textured source.
const NO_SOURCE: u32 = u32::MAX;

/// The welded mesh indexed by surface point, with the textured vertex of each corner.
pub(crate) struct Surface {
    /// Vertex table of the textured mesh plus appended splits and fills; `indices` name one
    /// representative per surface point.
    pub(crate) mesh: MeshEditBuffers,
    textured: Vec<EditVertex>,
    /// Index into `textured` for each entry of `mesh.indices`.
    corners: Vec<u32>,
    /// Surface point of each textured vertex a triangle uses; the others name themselves.
    point_of: Vec<u32>,
    has_seams: bool,
}

impl Surface {
    /// `points` names one representative vertex for each entry of `textured.indices`.
    pub(crate) fn new(textured: MeshEditBuffers, points: Vec<u32>) -> Self {
        let mut point_of: Vec<u32> = (0..=u32::MAX).take(textured.vertices.len()).collect();
        for (&corner, &point) in textured.indices.iter().zip(&points) {
            point_of[corner as usize] = point;
        }
        let has_seams = points != textured.indices;
        Self {
            textured: textured.vertices.clone(),
            corners: textured.indices,
            mesh: MeshEditBuffers {
                vertices: textured.vertices,
                indices: points,
                topology: textured.topology,
            },
            point_of,
            has_seams,
        }
    }

    /// Keep the flagged triangles, in order.
    pub(crate) fn retain_triangles(&mut self, keep: &[bool]) {
        retain(&mut self.mesh.indices, keep);
        retain(&mut self.corners, keep);
    }

    pub(crate) fn reverse_triangle(&mut self, triangle: usize) {
        self.mesh.indices.swap(triangle * 3 + 1, triangle * 3 + 2);
        self.corners.swap(triangle * 3 + 1, triangle * 3 + 2);
    }

    /// Give every rim vertex the UV of the face that owns its rim edge, so generated cap
    /// vertices blend the UVs of the chart around the hole.
    pub(crate) fn carry_rim_uvs(&mut self) {
        if self.has_seams {
            set_rim_uvs(&mut self.mesh, &self.corners, &self.textured);
        }
    }

    /// [`Self::carry_rim_uvs`] for `mesh`, made of the triangles of this one that `keep` flags.
    pub(crate) fn carry_rim_uvs_into(&self, mesh: &mut MeshEditBuffers, keep: Option<&[bool]>) {
        let mut corners = self.corners.clone();
        if let Some(keep) = keep {
            retain(&mut corners, keep);
        }
        set_rim_uvs(mesh, &corners, &self.textured);
    }

    /// Take over a filled mesh whose first triangles are the ones `keep` flags and whose
    /// remaining triangles are caps.
    pub(crate) fn accept_fill(&mut self, filled: MeshEditBuffers, keep: Option<&[bool]>) {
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
            for (vertex, corner) in rim_corners(&self.mesh.indices, &self.corners) {
                corner_of[vertex as usize] = corner;
            }
        }
        self.corners
            .extend(cap_indices.iter().map(|&index| corner_of[index as usize]));
        self.mesh.indices.extend(cap_indices);
    }

    /// The mesh with one vertex per surface point and textured vertex; textured vertices keep
    /// their indices, split copies, corners joined to another point and generated vertices
    /// follow.
    ///
    /// # Errors
    /// [`MeshEditError::MalformedMesh`] when the vertex count exceeds `u32::MAX`.
    pub(crate) fn into_textured_mesh(self) -> Result<MeshEditBuffers, MeshEditError> {
        let Self {
            mut mesh,
            textured,
            corners,
            point_of,
            ..
        } = self;
        let mut used = vec![false; textured.len()];
        let mut added: Vec<(u32, u32)> = Vec::new();
        for (&vertex, &corner) in mesh.indices.iter().zip(&corners) {
            if point_of.get(corner as usize) == Some(&vertex) {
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
            let point = mesh.vertices[vertex as usize];
            let own_point = point_of
                .get(corner as usize)
                .map(|&own| mesh.vertices[own as usize].position);
            let joined = own_point
                .is_some_and(|own| Vec3::from_array(own) != Vec3::from_array(point.position));
            // A seam twin that only the split fan uses already is a vertex of its own.
            if !joined
                && let Some(used) = used.get_mut(corner as usize)
                && !std::mem::replace(used, true)
            {
                output_of.push(corner);
                continue;
            }
            output_of.push(u32::try_from(vertices.len()).map_err(|_| {
                MeshEditError::MalformedMesh {
                    reason: "vertex count with texture seams exceeds u32::MAX".to_string(),
                }
            })?);
            vertices.push(match vertices.get(corner as usize) {
                Some(source) if joined => EditVertex {
                    position: point.position,
                    ..*source
                },
                Some(source) => *source,
                None => point,
            });
        }

        for (index, corner) in mesh.indices.iter_mut().zip(corners) {
            *index = added
                .binary_search(&(*index, corner))
                .map_or(corner, |at| output_of[at]);
        }
        mesh.vertices = vertices;
        Ok(mesh)
    }
}

fn set_rim_uvs(mesh: &mut MeshEditBuffers, corners: &[u32], textured: &[EditVertex]) {
    for (vertex, corner) in rim_corners(&mesh.indices, corners) {
        mesh.vertices[vertex as usize].uv = textured[corner as usize].uv;
    }
}

/// Start vertex of every rim edge with the textured corner of the face that owns it.
fn rim_corners(indices: &[u32], corners: &[u32]) -> Vec<(u32, u32)> {
    edge_incidence(indices)
        .chunk_by(|a, b| a.0 == b.0)
        .filter_map(|faces| match faces {
            &[((a, b), triangle)] => (triangle * 3..triangle * 3 + 3).find_map(|slot| {
                let next = if slot % 3 == 2 { slot - 2 } else { slot + 1 };
                let (from, to) = (indices[slot], indices[next]);
                ((from.min(to), from.max(to)) == (a, b)).then_some((from, corners[slot]))
            }),
            _ => None,
        })
        .collect()
}

fn retain(indices: &mut Vec<u32>, keep: &[bool]) {
    let mut slot = 0;
    indices.retain(|_| {
        let kept = keep[slot / 3];
        slot += 1;
        kept
    });
}
