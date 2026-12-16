//! Tests for bridge split cap construction and provenance.

use glam::{DVec3, Vec3};

use crate::bridge_split::cap::{
    cap_open_part, cap_open_part_with_provenance, cap_surface_part_best_effort,
    cap_surface_part_best_effort_with_provenance,
};

use crate::bridge_split::lineage::{ClipProvenance, LineageKey, VertexLineage};
use crate::{
    BridgeSplitError, EditVertex, MeshEditBuffers, MeshTopology, validate_bridge_split_part,
};

const ALIAS_COLOR: [u8; 4] = [19, 81, 207, 255];
const TANGENT_COLOR: [u8; 4] = [27, 91, 203, 255];

#[test]
fn thin_but_nonzero_cut_cap_remains_manufacturable() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([1.0, 1.0e-9, 0.0]),
            EditVertex::at([0.0, 0.0, 1.0]),
        ],
        indices: vec![0, 1, 3, 1, 2, 3, 2, 0, 3],
        topology: MeshTopology::TriangleMesh,
    };

    let (capped, loops) = cap_open_part(mesh, &[[0, 1], [1, 2], [2, 0]], DVec3::NEG_Z)
        .expect("a nonzero cut cap must not be rejected only for being thin");

    assert_eq!(loops, 1);
    assert_eq!(capped.triangle_count(), 4);
    assert_eq!(validate_bridge_split_part(&capped), Ok(1));
}

#[test]
fn surface_cap_keeps_valid_loops_when_another_loop_is_unusable() {
    let vertices = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(2.0, 0.0, 0.0),
        Vec3::new(2.0, 2.0, 0.0),
        Vec3::new(0.0, 2.0, 0.0),
        Vec3::new(4.0, 0.0, 0.0),
        Vec3::new(6.0, 0.0, 0.0),
        Vec3::new(6.0, 2.0, 0.2),
        Vec3::new(4.0, 2.0, 0.0),
    ];
    let mesh = MeshEditBuffers {
        vertices: vertices
            .into_iter()
            .map(|position| EditVertex::at(position.to_array()))
            .collect(),
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let cut_edges = [
        [0, 1],
        [1, 2],
        [2, 3],
        [3, 0],
        [4, 5],
        [5, 6],
        [6, 7],
        [7, 4],
    ];

    let (capped, loop_count) = cap_surface_part_best_effort(mesh, &cut_edges, DVec3::Z)
        .expect("the valid loop must survive the unusable loop");

    assert_eq!(loop_count, 1);
    assert_eq!(capped.indices.len(), 6);
    assert!(
        capped
            .vertices
            .iter()
            .any(|vertex| vertex.position == [0.0, 0.0, 0.0])
    );
    assert!(
        capped
            .vertices
            .iter()
            .any(|vertex| vertex.position == [2.0, 2.0, 0.0])
    );
}

fn invalid_nested_rim_mesh() -> (MeshEditBuffers, Vec<[u32; 2]>, u32) {
    let rings = [
        vec![
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [4.0, 4.0, 0.0],
            [0.0, 4.0, 0.0],
        ],
        vec![
            [1.0, 1.0, 0.0],
            [3.0, 3.0, 0.0],
            [3.0, 1.0, 0.0],
            [1.0, 3.0, 0.0],
        ],
        vec![
            [8.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 2.0, 0.0],
            [8.0, 2.0, 0.0],
        ],
    ];
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut cut_edges = Vec::new();
    for ring in rings {
        let base = u32::try_from(vertices.len()).expect("small fixture");
        for z in [0.0, 1.0] {
            vertices.extend(ring.iter().map(|p| EditVertex::at([p[0], p[1], z])));
        }
        for i in 0..4 {
            let a = base + i;
            let b = base + (i + 1) % 4;
            indices.extend_from_slice(&[a, b, b + 4, a, b + 4, a + 4]);
            cut_edges.push([a, b]);
        }
    }
    let mut mesh = MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    };
    let alias = u32::try_from(mesh.vertices.len()).expect("small fixture");
    for position in [[0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [-1.0, 1.0, 0.0]] {
        let mut vertex = EditVertex::at(position);
        vertex.color = ALIAS_COLOR;
        mesh.vertices.push(vertex);
    }
    mesh.indices
        .extend_from_slice(&[alias, alias + 1, alias + 2]);
    (mesh, cut_edges, alias)
}

fn invalid_nested_rim_provenance(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    alias: u32,
) -> ClipProvenance {
    let lineage = |vertex| VertexLineage {
        key: LineageKey::SourceCorner { vertex, fan: 0 },
        ambiguous: false,
    };
    let mut corner_lineages: Vec<_> = mesh.indices[..mesh.indices.len() - 3]
        .iter()
        .map(|&vertex| lineage(vertex))
        .collect();
    corner_lineages.extend([lineage(0), lineage(alias + 1), lineage(alias + 2)]);
    let cut_edge_lineages = cut_edges
        .iter()
        .map(|&[first, second]| [lineage(first), lineage(second)])
        .collect();
    ClipProvenance {
        corner_lineages,
        cut_edge_lineages,
    }
}

fn assert_invalid_nested_rim_region_caps_alias(
    result: &MeshEditBuffers,
    source_faces: usize,
    capped: usize,
) {
    assert_eq!(
        capped, 1,
        "an invalid inner contour cannot disappear into an outer lid"
    );
    assert_eq!(result.triangle_count(), source_faces + 2);
    let new_cap_faces = &result.indices.as_chunks::<3>().0[source_faces..];
    assert_eq!(new_cap_faces.len(), 2);
    assert!(
        new_cap_faces
            .iter()
            .flatten()
            .all(|&index| { result.vertices[index as usize].position[0] >= 8.0 })
    );
    let alias_after_index = result
        .vertices
        .iter()
        .position(|vertex| vertex.color == ALIAS_COLOR && vertex.position == [0.0, 0.0, 0.0])
        .expect("the alias payload survives compaction");
    let alias_after = u32::try_from(alias_after_index).expect("small output");
    assert!(result.indices.contains(&alias_after));
    assert!(result.vertices.iter().enumerate().any(|(index, vertex)| {
        index != alias_after_index && vertex.position == [0.0, 0.0, 0.0]
    }));
}

#[test]
fn surface_cap_preserves_a_region_with_an_invalid_nested_rim() {
    let (mesh, cut_edges, alias) = invalid_nested_rim_mesh();
    let provenance = invalid_nested_rim_provenance(&mesh, &cut_edges, alias);
    let source_faces = mesh.triangle_count();
    let (result, capped) =
        cap_surface_part_best_effort_with_provenance(mesh, &cut_edges, &provenance, DVec3::Z)
            .expect("the independent valid region remains usable");
    assert_invalid_nested_rim_region_caps_alias(&result, source_faces, capped);
}

fn ambiguous_nested_rim_mesh() -> (MeshEditBuffers, Vec<[u32; 2]>) {
    let rings = [
        [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]],
        [[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]],
        [[8.0, 0.0], [10.0, 0.0], [10.0, 2.0], [8.0, 2.0]],
    ];
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut cut_edges = Vec::new();
    for ring in rings {
        let base = u32::try_from(vertices.len()).expect("small fixture");
        for z in [0.0, 1.0] {
            vertices.extend(
                ring.iter()
                    .map(|point| EditVertex::at([point[0], point[1], z])),
            );
        }
        for edge in 0..4 {
            let first = base + edge;
            let second = base + (edge + 1) % 4;
            indices.extend_from_slice(&[first, second, second + 4, first, second + 4, first + 4]);
            cut_edges.push([first, second]);
        }
    }

    let tangent = u32::try_from(vertices.len()).expect("small fixture");
    for position in [[1.0, 1.0, 0.0], [3.0, 1.0, 0.0], [3.2, 1.4, 1.0]] {
        let mut vertex = EditVertex::at(position);
        vertex.color = TANGENT_COLOR;
        vertices.push(vertex);
    }
    indices.extend_from_slice(&[tangent, tangent + 1, tangent + 2]);
    cut_edges.push([tangent, tangent + 1]);
    let mesh = MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    };
    (mesh, cut_edges)
}

fn ambiguous_nested_rim_provenance(
    mesh: &MeshEditBuffers,
    cut_edges: &[[u32; 2]],
) -> ClipProvenance {
    let lineage = |vertex| VertexLineage {
        key: LineageKey::SourceCorner { vertex, fan: 0 },
        ambiguous: false,
    };
    ClipProvenance {
        corner_lineages: mesh.indices.iter().map(|&vertex| lineage(vertex)).collect(),
        cut_edge_lineages: cut_edges
            .iter()
            .map(|&[first, second]| [lineage(first), lineage(second)])
            .collect(),
    }
}

fn assert_ambiguous_rim_caps_distant_region_and_keeps_tangent_face(
    result: &MeshEditBuffers,
    capped: usize,
    source_faces: usize,
) {
    assert_eq!(capped, 1);
    assert_eq!(result.triangle_count(), source_faces + 2);
    let new_cap_faces = &result.indices.as_chunks::<3>().0[source_faces..];
    assert!(
        new_cap_faces
            .iter()
            .flatten()
            .all(|&index| { result.vertices[index as usize].position[0] >= 8.0 })
    );

    let tangent_face = result
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .find(|face| {
            face.iter()
                .all(|&index| result.vertices[index as usize].color == TANGENT_COLOR)
        })
        .expect("the tangent face remains in the output");
    for position in [[1.0, 1.0, 0.0], [3.0, 1.0, 0.0]] {
        let tangent_index = tangent_face
            .iter()
            .copied()
            .find(|&index| result.vertices[index as usize].position == position)
            .expect("the tangent endpoint remains referenced");
        let shell_index = result
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|face| {
                !face
                    .iter()
                    .all(|&index| result.vertices[index as usize].color == TANGENT_COLOR)
            })
            .flat_map(|face| face.iter().copied())
            .find(|&index| result.vertices[index as usize].position == position)
            .expect("the inner shell keeps its separate rim endpoint");
        assert_ne!(tangent_index, shell_index);
    }
}

#[test]
fn ambiguous_nested_rim_keeps_its_lumen_open_and_caps_a_distant_region() {
    let (mesh, cut_edges) = ambiguous_nested_rim_mesh();
    let provenance = ambiguous_nested_rim_provenance(&mesh, &cut_edges);
    let source_faces = mesh.triangle_count();
    // A tangent face repeats an inner-rim segment at distinct payload vertices;
    // the conflicting endpoint lineage marks that source edge ambiguous.
    assert!(matches!(
        cap_open_part_with_provenance(mesh.clone(), &cut_edges, &provenance, DVec3::Z,),
        Err(BridgeSplitError::DamagedCutRim { .. })
    ));
    // Best-effort mode leaves the ambiguous component uncapped. Only the distant region is capped.
    let (result, capped) =
        cap_surface_part_best_effort_with_provenance(mesh, &cut_edges, &provenance, DVec3::Z)
            .expect("the distant independent region remains cap-able");
    assert_ambiguous_rim_caps_distant_region_and_keeps_tangent_face(&result, capped, source_faces);
}
