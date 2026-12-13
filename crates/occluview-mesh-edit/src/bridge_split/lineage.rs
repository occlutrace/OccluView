use std::collections::{BTreeMap, BTreeSet};

use crate::topology::CanonicalTopology;
use crate::topology_analysis::{edge_faces, edge_incidence, vertex_fan_clusters};
use crate::{BridgeSplitError, MeshEditError};

/// Provenance key of a source corner or edge. `vertex` and `edge` are
/// canonical-topology ids, not buffer indices. `fan` is the corner fan id; a
/// `SourceEdge` uses fan 0 when the edge is manifold and the face id otherwise.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LineageKey {
    SourceCorner { vertex: u32, fan: usize },
    SourceEdge { edge: (u32, u32), fan: usize },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct VertexLineage {
    pub(crate) key: LineageKey,
    /// True when the source corner cannot be identified uniquely (duplicate
    /// face or non-manifold fan); cap aliasing must skip it.
    pub(crate) ambiguous: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ClipProvenance {
    /// Source-fan lineage of each emitted triangle corner; parallel to this
    /// part's indices.
    pub(crate) corner_lineages: Vec<VertexLineage>,
    /// Source-fan lineage of each cut edge endpoint; parallel to this part's
    /// cut edges.
    pub(crate) cut_edge_lineages: Vec<[VertexLineage; 2]>,
}

pub(super) struct SourceLineage {
    pub(super) corners: Vec<VertexLineage>,
    pub(super) edges: Vec<VertexLineage>,
}

/// Per-corner and per-edge source-fan keys for the canonical topology, with an
/// ambiguous flag for duplicate faces and non-manifold edges.
pub(super) fn build_source_lineage(
    topology: &CanonicalTopology,
) -> Result<SourceLineage, BridgeSplitError> {
    let indices = topology.indices();
    let face_count = indices.len() / 3;
    let incidence = edge_incidence(indices);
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
        // `vertex_fan_clusters` unions faces that share an edge even when it
        // has more than two incidences, so a cluster is not proof that corner
        // aliases are safe: mark every incident corner fan ambiguous.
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
            let incident_faces = edge_faces(&incidence, edge);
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

    let edges = edges
        .into_iter()
        .map(|lineage| {
            lineage.ok_or_else(|| MeshEditError::MalformedMesh {
                reason: "bridge split source edge has no fan lineage".to_string(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(SourceLineage { corners, edges })
}
