//! Canonical weld keys and topology recovery for triangle meshes, including STL-style soups.
//!
//! A weld key is the position bits, with `-0.0` folded to `+0.0`, plus the sRGBA
//! color for full-payload keys. `canonical_topology` maps every vertex to the
//! lowest-index representative of its key and rewrites the indices; the vertex
//! array and its order are unchanged, so merged duplicates stay in place and
//! unreferenced. `weld_soup_topology` returns `Ok(None)` when no vertex shares a key.

use super::{EditVertex, MeshEditBuffers, MeshEditError};

/// Weld key: exact position bits and sRGBA color; normals and UVs are excluded.
type SoupWeldKey = ([u32; 3], [u8; 4]);

/// Which vertex payload fields decide that two vertices share a weld key.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum TopologyWeldPolicy {
    /// Position bits and sRGBA color; normals and UVs are ignored.
    FullPayload,
    /// Position bits only; for connectivity checks that must ignore attributes.
    PositionOnly,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TopologyWeldKey {
    FullPayload(SoupWeldKey),
    PositionOnly([u32; 3]),
}

/// Rewritten index buffer and the number of vertex entries merged into an earlier
/// representative.
#[derive(Clone, Debug)]
pub(crate) struct CanonicalTopology {
    indices: Vec<u32>,
    merged_vertex_count: usize,
}

impl CanonicalTopology {
    pub(crate) fn indices(&self) -> &[u32] {
        &self.indices
    }
}

/// Identity canonicalization: the existing indices with nothing merged.
pub(crate) fn indexed_topology(mesh: &MeshEditBuffers) -> CanonicalTopology {
    CanonicalTopology {
        indices: mesh.indices.clone(),
        merged_vertex_count: 0,
    }
}

fn soup_weld_key(vertex: &EditVertex) -> SoupWeldKey {
    (canonical_position_key(vertex.position), vertex.color)
}

/// Exact bit key for a position, with `-0.0` folded to `+0.0`.
pub(crate) fn canonical_position_key(position: [f32; 3]) -> [u32; 3] {
    position.map(|component| {
        if component == 0.0 {
            0.0_f32.to_bits()
        } else {
            component.to_bits()
        }
    })
}

fn topology_weld_key(vertex: &EditVertex, policy: TopologyWeldPolicy) -> TopologyWeldKey {
    match policy {
        TopologyWeldPolicy::FullPayload => TopologyWeldKey::FullPayload(soup_weld_key(vertex)),
        TopologyWeldPolicy::PositionOnly => {
            TopologyWeldKey::PositionOnly(canonical_position_key(vertex.position))
        }
    }
}

/// Map every vertex to the representative of its weld key and rewrite the indices.
/// The vertex array is not changed, so merged duplicates stay unreferenced. Errors
/// on an out-of-range index or a representative above `u32::MAX`.
pub(crate) fn canonical_topology(
    mesh: &MeshEditBuffers,
    policy: TopologyWeldPolicy,
) -> Result<CanonicalTopology, MeshEditError> {
    let vertex_count = mesh.vertices.len();

    let mut keyed: Vec<(TopologyWeldKey, usize)> = mesh
        .vertices
        .iter()
        .enumerate()
        .map(|(index, vertex)| (topology_weld_key(vertex, policy), index))
        .collect();
    keyed.sort_unstable();

    let mut representative_of: Vec<usize> = (0..vertex_count).collect();
    let mut merged_vertex_count = 0_usize;
    let mut run_start = 0;
    for scan in 1..=keyed.len() {
        if scan != keyed.len() && keyed[scan].0 == keyed[run_start].0 {
            continue;
        }
        let representative = keyed[run_start].1;
        for entry in &keyed[run_start..scan] {
            if entry.1 != representative {
                representative_of[entry.1] = representative;
                merged_vertex_count += 1;
            }
        }
        run_start = scan;
    }

    let representative_of = representative_of
        .into_iter()
        .map(|representative| {
            u32::try_from(representative).map_err(|_| MeshEditError::MalformedMesh {
                reason: "welded representative id exceeds u32::MAX".to_string(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut indices = Vec::with_capacity(mesh.indices.len());
    for (at_index, &index) in mesh.indices.iter().enumerate() {
        let representative = representative_of.get(index as usize).ok_or_else(|| {
            MeshEditError::MalformedMesh {
                reason: format!(
                    "index {index} at position {at_index} is out of range for vertex_count {vertex_count}"
                ),
            }
        })?;
        indices.push(*representative);
    }

    Ok(CanonicalTopology {
        indices,
        merged_vertex_count,
    })
}

/// Weld an STL-style triangle soup by rewriting the indices; the vertex array keeps
/// its order, so merged duplicates stay unreferenced and the representative's normal
/// and UV win. `Ok(None)` when nothing merges; malformed indices return `MalformedMesh`.
pub(crate) fn weld_soup_topology(
    mesh: &MeshEditBuffers,
) -> Result<Option<MeshEditBuffers>, MeshEditError> {
    let canonical = canonical_topology(mesh, TopologyWeldPolicy::FullPayload)?;
    if canonical.merged_vertex_count == 0 {
        return Ok(None);
    }
    Ok(Some(MeshEditBuffers {
        vertices: mesh.vertices.clone(),
        indices: canonical.indices,
        topology: mesh.topology,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MeshTopology;

    #[test]
    fn indices_without_vertices_are_rejected() {
        let mesh = MeshEditBuffers {
            vertices: Vec::new(),
            indices: vec![0, 1, 2],
            topology: MeshTopology::TriangleMesh,
        };
        assert!(matches!(
            canonical_topology(&mesh, TopologyWeldPolicy::PositionOnly),
            Err(MeshEditError::MalformedMesh { .. })
        ));
    }

    #[test]
    fn weld_key_folds_negative_zero_and_respects_payload_policy() {
        let mut mesh = MeshEditBuffers {
            vertices: vec![
                EditVertex::at([0.0, 0.0, 0.0]),
                EditVertex::at([-0.0, 0.0, 0.0]),
                EditVertex::at([1.0, 0.0, 0.0]),
                EditVertex::at([0.0, 1.0, 0.0]),
            ],
            indices: vec![0, 2, 3, 1, 2, 3],
            topology: MeshTopology::TriangleMesh,
        };

        let folded = canonical_topology(&mesh, TopologyWeldPolicy::FullPayload).expect("weld key");
        assert_eq!(folded.indices, vec![0, 2, 3, 0, 2, 3]);
        assert_eq!(folded.merged_vertex_count, 1);

        mesh.vertices[1].color = [10, 20, 30, 255];
        let colored = canonical_topology(&mesh, TopologyWeldPolicy::FullPayload).expect("weld key");
        assert_eq!(colored.merged_vertex_count, 0);

        let positioned =
            canonical_topology(&mesh, TopologyWeldPolicy::PositionOnly).expect("weld key");
        assert_eq!(positioned.indices, vec![0, 2, 3, 0, 2, 3]);
        assert_eq!(positioned.merged_vertex_count, 1);
    }
}
