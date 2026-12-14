//! Source lineage for clipped bridge parts.
//!
//! Each emitted triangle corner maps to the canonical-topology corner or edge it
//! came from, and each cut-edge endpoint carries its source lineage. A cap aliases
//! coincident rim vertices that share a position and source lineage; a different
//! fan keeps its own index, but two rim vertices with the same position and lineage
//! are aliased even when their payloads differ.

use std::collections::{BTreeMap, BTreeSet};

use crate::topology::CanonicalTopology;
use crate::topology_analysis::{edge_faces, edge_incidence, vertex_fan_clusters, EdgeIncidence};
use crate::{BridgeSplitError, MeshEditError};

/// Provenance key of a source corner or edge; ids are canonical-topology ids.
/// `fan` is the corner fan id, or for an edge 0 when manifold and the face id otherwise.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum LineageKey {
    SourceCorner { vertex: u32, fan: usize },
    SourceEdge { edge: (u32, u32), fan: usize },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) struct VertexLineage {
    pub(super) key: LineageKey,
    /// True when this corner's fan is not a reliable identity (duplicate face or
    /// non-manifold edge); cap aliasing must skip it.
    pub(super) ambiguous: bool,
}

/// Source-fan lineage of a clipped part: one entry per emitted triangle corner and
/// one per cut-edge endpoint, in emission order.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ClipProvenance {
    /// Source-fan lineage of each emitted triangle corner.
    pub(super) corner_lineages: Vec<VertexLineage>,
    /// Source lineage of both endpoints of each emitted cut edge, in emission order.
    pub(super) cut_edge_lineages: Vec<[VertexLineage; 2]>,
}

/// Canonical indices with per-corner and per-edge source lineage, three entries per face.
pub(super) struct SourceLineage<'a> {
    pub(super) canonical: &'a [u32],
    pub(super) corners: Vec<VertexLineage>,
    pub(super) edges: Vec<VertexLineage>,
}

/// Build per-corner and per-edge source lineage from the canonical topology.
pub(super) fn build_source_lineage(
    topology: &CanonicalTopology,
) -> Result<SourceLineage<'_>, BridgeSplitError> {
    let indices = topology.indices();
    let incidence = edge_incidence(indices);
    let duplicate_faces = duplicate_face_flags(indices);
    let corners = corner_lineages(indices, &duplicate_faces);

    let mut ambiguous_corner_fans = BTreeSet::new();
    for (face, &duplicate) in duplicate_faces.iter().enumerate() {
        if duplicate {
            for corner in 0..3 {
                if let Some(lineage) = corners[face * 3 + corner] {
                    ambiguous_corner_fans.insert(lineage.key);
                }
            }
        }
    }

    let mut ambiguous_edges = BTreeSet::new();
    let mut incidence_start = 0;
    while incidence_start < incidence.len() {
        let edge = incidence[incidence_start].0;
        let mut incidence_end = incidence_start + 1;
        while incidence_end < incidence.len() && incidence[incidence_end].0 == edge {
            incidence_end += 1;
        }
        let incident_faces = &incidence[incidence_start..incidence_end];
        if incident_faces.len() > 2
            || incident_faces
                .iter()
                .any(|&(_, face)| duplicate_faces[face])
        {
            ambiguous_edges.insert(edge);
        }
        // A cluster can span a non-manifold edge, so mark every incident corner fan ambiguous.
        if incident_faces.len() > 2 {
            for &(_, face) in incident_faces {
                for corner in 0..3 {
                    let lineage = corners[face * 3 + corner].ok_or_else(|| {
                        MeshEditError::MalformedMesh {
                            reason: "bridge split source corner lost its fan lineage".to_string(),
                        }
                    })?;
                    if edge.0 == indices[face * 3 + corner]
                        || edge.1 == indices[face * 3 + corner]
                    {
                        ambiguous_corner_fans.insert(lineage.key);
                    }
                }
            }
        }
        incidence_start = incidence_end;
    }

    let corners = corners
        .into_iter()
        .map(|lineage| {
            let mut lineage = lineage.ok_or_else(|| MeshEditError::MalformedMesh {
                reason: "bridge split source corner has no fan lineage".to_string(),
            })?;
            lineage.ambiguous |= ambiguous_corner_fans.contains(&lineage.key);
            Ok(lineage)
        })
        .collect::<Result<Vec<_>, MeshEditError>>()?;

    let edges = edge_lineages(indices, &incidence, &ambiguous_edges);
    let edges = edges
        .into_iter()
        .map(|lineage| {
            lineage.ok_or_else(|| MeshEditError::MalformedMesh {
                reason: "bridge split source edge has no fan lineage".to_string(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(SourceLineage {
        canonical: indices,
        corners,
        edges,
    })
}

fn duplicate_face_flags(indices: &[u32]) -> Vec<bool> {
    let face_count = indices.len() / 3;
    let mut duplicate_faces = vec![false; face_count];
    let mut face_keys: Vec<([u32; 3], usize)> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .map(|(face, triangle)| {
            let mut key = *triangle;
            key.sort_unstable();
            (key, face)
        })
        .collect();
    face_keys.sort_unstable();
    let mut run_start = 0;
    while run_start < face_keys.len() {
        let mut run_end = run_start + 1;
        while run_end < face_keys.len() && face_keys[run_end].0 == face_keys[run_start].0 {
            run_end += 1;
        }
        if run_end - run_start > 1 {
            for &(_, face) in &face_keys[run_start..run_end] {
                duplicate_faces[face] = true;
            }
        }
        run_start = run_end;
    }
    duplicate_faces
}

fn corner_lineages(indices: &[u32], duplicate_faces: &[bool]) -> Vec<Option<VertexLineage>> {
    let mut vertex_faces = BTreeMap::<u32, Vec<usize>>::new();
    for (face, triangle) in indices.as_chunks::<3>().0.iter().enumerate() {
        for &vertex in triangle {
            vertex_faces.entry(vertex).or_default().push(face);
        }
    }

    let mut corners = vec![None; indices.len()];
    for (vertex, faces) in &mut vertex_faces {
        faces.sort_unstable();
        faces.dedup();
        let (fan_for_face, _) = vertex_fan_clusters(indices, *vertex, faces);
        for (local_face, &face) in faces.iter().enumerate() {
            for corner in 0..3 {
                if indices[face * 3 + corner] == *vertex {
                    corners[face * 3 + corner] = Some(VertexLineage {
                        key: LineageKey::SourceCorner {
                            vertex: *vertex,
                            fan: fan_for_face[local_face],
                        },
                        ambiguous: duplicate_faces[face],
                    });
                }
            }
        }
    }
    corners
}

fn edge_lineages(
    indices: &[u32],
    incidence: &[EdgeIncidence],
    ambiguous_edges: &BTreeSet<(u32, u32)>,
) -> Vec<Option<VertexLineage>> {
    let mut edges = vec![None; indices.len()];
    for (face, triangle) in indices.as_chunks::<3>().0.iter().enumerate() {
        for local_edge in 0..3 {
            let first = triangle[local_edge];
            let second = triangle[(local_edge + 1) % 3];
            let edge = if first < second {
                (first, second)
            } else {
                (second, first)
            };
            let incident_faces = edge_faces(incidence, edge);
            let fan = if incident_faces.len() == 2 {
                0
            } else {
                face
            };
            edges[face * 3 + local_edge] = Some(VertexLineage {
                key: LineageKey::SourceEdge { edge, fan },
                ambiguous: ambiguous_edges.contains(&edge),
            });
        }
    }
    edges
}
