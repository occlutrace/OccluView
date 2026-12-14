use std::collections::BTreeMap;

use glam::DVec3;

use super::{closed_cube, closed_u_prism, exploded_cube_with_payload_seams, request};
use crate::bridge_split::rims::{
    build_closed_cut_loops, build_closed_cut_loops_with_provenance, build_cut_loops,
    build_cut_loops_with_provenance,
};
use crate::bridge_split::cap::cap_open_part;
use crate::bridge_split::lineage::{ClipProvenance, LineageKey, VertexLineage};
use crate::{
    split_bridge, validate_bridge_split_part, BridgeSplitError, EditVertex, MeshEditBuffers,
    MeshEditError, MeshTopology,
};

#[test]
fn branching_cut_graph_is_refused() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([-1.0, 0.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 2], [2, 0], [0, 3], [3, 2]];

    assert!(matches!(
        build_cut_loops(&mesh, &edges),
        Err(BridgeSplitError::DamagedCutRim { reason })
            if reason == "cut rim has a branching outgoing junction"
    ));
}

#[test]
fn opposing_cut_segments_are_refused_by_the_strict_walker() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };

    assert!(matches!(
        build_cut_loops(&mesh, &[[0, 1], [1, 0]]),
        Err(BridgeSplitError::DamagedCutRim { reason })
            if reason == "cut rim contains opposing duplicate segments"
    ));
}

#[test]
fn cut_graph_with_one_way_branch_is_refused() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([-1.0, 0.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 2], [2, 0], [3, 2]];

    assert!(matches!(
        build_cut_loops(&mesh, &edges),
        Err(BridgeSplitError::DamagedCutRim { reason })
            if reason == "cut rim has a branching incoming junction"
    ));
}

#[test]
fn collapsed_cut_edge_is_refused_by_the_strict_walker() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 2], [2, 0]];

    assert!(matches!(
        build_cut_loops(&mesh, &edges),
        Err(BridgeSplitError::DamagedCutRim { reason })
            if reason == "cut edge collapsed to one geometric point"
    ));
}

#[test]
fn surface_recovery_refuses_a_fully_collapsed_cut() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 0]];

    assert!(matches!(
        build_closed_cut_loops(&mesh, &edges),
        Err(BridgeSplitError::DamagedCutRim { reason })
            if reason == "every cut segment collapsed to one geometric point"
    ));
}

#[test]
fn collapsed_cut_edge_is_skipped_by_the_surface_walker() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([1.0, 1.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([0.5, 0.5, 0.0]),
            EditVertex::at([0.5, 0.5, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let loops =
        build_closed_cut_loops(&mesh, &[[0, 1], [1, 2], [2, 3], [3, 0], [4, 5]])
            .expect("the remaining cut cycle is recovered");

    assert_eq!(loops.len(), 1);
    let mut vertices = loops[0].clone();
    vertices.sort_unstable();
    assert_eq!(vertices, vec![0, 1, 2, 3]);
}

#[test]
fn strict_walker_refuses_an_ambiguous_source_edge() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 2], [2, 0]];
    let lineage = |vertex: u32, ambiguous: bool| VertexLineage {
        key: LineageKey::SourceCorner { vertex, fan: 0 },
        ambiguous,
    };
    let provenance = ClipProvenance {
        corner_lineages: Vec::new(),
        cut_edge_lineages: vec![
            [lineage(0, true), lineage(1, false)],
            [lineage(1, false), lineage(2, false)],
            [lineage(2, false), lineage(0, true)],
        ],
    };

    assert!(matches!(
        build_cut_loops_with_provenance(&mesh, &edges, &provenance),
        Err(BridgeSplitError::DamagedCutRim { reason })
            if reason == "cut rim contains an ambiguous source edge"
    ));
}

#[test]
fn strict_walker_refuses_two_source_lineages_at_one_position() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 2], [2, 0]];
    let lineage = |vertex: u32, fan: usize| VertexLineage {
        key: LineageKey::SourceCorner { vertex, fan },
        ambiguous: false,
    };
    let provenance = ClipProvenance {
        corner_lineages: Vec::new(),
        cut_edge_lineages: vec![
            [lineage(0, 0), lineage(1, 0)],
            [lineage(1, 0), lineage(2, 0)],
            [lineage(2, 0), lineage(0, 1)],
        ],
    };

    assert!(matches!(
        build_cut_loops_with_provenance(&mesh, &edges, &provenance),
        Err(BridgeSplitError::DamagedCutRim { reason })
            if reason == "cut rim has ambiguous source lineage at a vertex"
    ));
}

#[test]
fn surface_recovery_marks_an_ambiguous_edge_cycle_uncapped() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([1.0, 1.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5]];
    let lineage = |vertex: u32| VertexLineage {
        key: LineageKey::SourceCorner { vertex, fan: 0 },
        ambiguous: false,
    };
    let provenance = ClipProvenance {
        corner_lineages: Vec::new(),
        cut_edge_lineages: edges
            .iter()
            .map(|&[first, second]| [lineage(first), lineage(second)])
            .collect(),
    };

    let loops = build_closed_cut_loops_with_provenance(&mesh, &edges, &provenance)
        .expect("the simple cycle is still recovered");

    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].vertices.len(), 4);
    assert!(!loops[0].bounds_only);
    assert!(!loops[0].cap_eligible);
}

#[test]
fn surface_recovery_marks_a_conflicting_vertex_lineage_cycle_uncapped() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([1.0, 1.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 2], [2, 3], [3, 0]];
    let lineage = |vertex: u32, fan: usize| VertexLineage {
        key: LineageKey::SourceCorner { vertex, fan },
        ambiguous: false,
    };
    let provenance = ClipProvenance {
        corner_lineages: Vec::new(),
        cut_edge_lineages: vec![
            [lineage(0, 0), lineage(1, 0)],
            [lineage(1, 0), lineage(2, 0)],
            [lineage(2, 0), lineage(3, 0)],
            [lineage(3, 0), lineage(0, 1)],
        ],
    };

    let loops = build_closed_cut_loops_with_provenance(&mesh, &edges, &provenance)
        .expect("the simple cycle is still recovered");

    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].vertices.len(), 4);
    assert!(!loops[0].bounds_only);
    assert!(!loops[0].cap_eligible);
}

#[test]
fn surface_recovery_returns_a_non_cycle_component_as_bounds_only() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([1.0, 1.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([3.0, 0.0, 0.0]),
            EditVertex::at([4.0, 0.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5]];
    let lineage = |vertex: u32| VertexLineage {
        key: LineageKey::SourceCorner { vertex, fan: 0 },
        ambiguous: false,
    };
    let provenance = ClipProvenance {
        corner_lineages: Vec::new(),
        cut_edge_lineages: edges
            .iter()
            .map(|&[first, second]| [lineage(first), lineage(second)])
            .collect(),
    };

    let loops = build_closed_cut_loops_with_provenance(&mesh, &edges, &provenance)
        .expect("the simple cycle is still recovered");

    assert_eq!(loops.len(), 2);
    let bounds_only = loops
        .iter()
        .find(|ring| ring.bounds_only)
        .expect("the open path is bounds-only");
    assert!(!bounds_only.cap_eligible);
    let mut open_vertices = bounds_only.vertices.clone();
    open_vertices.sort_unstable();
    assert_eq!(open_vertices, vec![4, 5]);
    let cycle = loops
        .iter()
        .find(|ring| !ring.bounds_only)
        .expect("the simple cycle is recovered");
    assert!(cycle.cap_eligible);
    assert_eq!(cycle.vertices.len(), 4);
}

#[test]
fn self_crossing_cut_loop_is_refused_without_partial_cap() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([4.0, 0.0, 0.0]),
            EditVertex::at([4.0, 4.0, 0.0]),
            EditVertex::at([0.0, 4.0, 0.0]),
            EditVertex::at([0.0, 2.0, 0.0]),
            EditVertex::at([2.0, 2.0, 0.0]),
            EditVertex::at([2.0, -2.0, 0.0]),
            EditVertex::at([0.0, -2.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [
        [0, 1],
        [1, 2],
        [2, 3],
        [3, 4],
        [4, 5],
        [5, 6],
        [6, 7],
        [7, 0],
    ];

    assert!(matches!(
        cap_open_part(mesh, &edges, DVec3::Z),
        Err(BridgeSplitError::CapFailed { reason })
            if reason == "planar cut loop is self-crossing"
    ));
}

#[test]
fn non_planar_cut_loop_is_refused() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([-1.0, -1.0, 0.0]),
            EditVertex::at([1.0, -1.0, 0.0]),
            EditVertex::at([1.0, 1.0, 0.02]),
            EditVertex::at([-1.0, 1.0, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let edges = [[0, 1], [1, 2], [2, 3], [3, 0]];

    assert!(matches!(
        cap_open_part(mesh, &edges, DVec3::Z),
        Err(BridgeSplitError::CapFailed { reason })
            if reason == "cut loops are not coplanar"
    ));
}

#[test]
fn side_with_multiple_physical_components_is_returned_as_one_logical_part() {
    let source = closed_u_prism();
    let original = source.clone();

    let result = split_bridge(&source, request()).expect("multi-shell logical side");

    assert_eq!(validate_bridge_split_part(&result.part_a), Ok(2));
    assert_eq!(validate_bridge_split_part(&result.part_b), Ok(1));
    assert_eq!(source, original);
}

#[test]
fn finite_disc_failure_leaves_source_untouched() {
    let source = closed_cube();
    let original = source.clone();
    let mut limited = request();
    limited.disc_radius_mm = 0.1;
    limited.max_disc_radius_mm = 0.1;

    assert!(matches!(
        split_bridge(&source, limited),
        Err(BridgeSplitError::DiscLimitExceeded { .. })
    ));
    assert_eq!(source, original);
}

#[test]
fn full_supported_kerf_range_produces_closed_parts() {
    for kerf_mm in [0.01, 1.0] {
        let mut split_request = request();
        split_request.kerf_mm = kerf_mm;
        let result = split_bridge(&closed_cube(), split_request).expect("supported kerf");
        assert_eq!(result.report.kerf_mm, kerf_mm);
        assert_eq!(result.report.part_a_cut_loops, 1);
        assert_eq!(result.report.part_b_cut_loops, 1);
        assert_eq!(validate_bridge_split_part(&result.part_a), Ok(1));
        assert_eq!(validate_bridge_split_part(&result.part_b), Ok(1));
    }
}

#[test]
fn split_welds_payload_seams_on_the_new_cut_rim() {
    let result = split_bridge(&exploded_cube_with_payload_seams(), request())
        .expect("payload-seamed closed surface splits");

    assert_eq!(cut_boundary_edge_count(&result.part_a, 0.025), 0);
    assert_eq!(cut_boundary_edge_count(&result.part_b, -0.025), 0);
    assert_eq!(validate_bridge_split_part(&result.part_a), Ok(1));
    assert_eq!(validate_bridge_split_part(&result.part_b), Ok(1));
}

fn cut_boundary_edge_count(mesh: &MeshEditBuffers, plane_x: f32) -> usize {
    let mut edges = BTreeMap::<(u32, u32), usize>::new();
    for face in mesh.indices.as_chunks::<3>().0 {
        for [first, second] in [[face[0], face[1]], [face[1], face[2]], [face[2], face[0]]] {
            let edge = if first < second {
                (first, second)
            } else {
                (second, first)
            };
            *edges.entry(edge).or_default() += 1;
        }
    }
    edges
        .into_iter()
        .filter(|((first, second), count)| {
            *count == 1
                && [*first, *second].into_iter().all(|index| {
                    (mesh.vertices[index as usize].position[0] - plane_x).abs() <= 1.0e-5
                })
        })
        .count()
}

#[test]
fn unrepresentable_absolute_kerf_is_refused_instead_of_silently_collapsing() {
    let mut source = closed_cube();
    for vertex in &mut source.vertices {
        vertex.position[0] += 1_000_000.0;
    }
    let mut split_request = request();
    split_request.center.x = 1_000_000.0;

    assert!(matches!(
        split_bridge(&source, split_request),
        Err(BridgeSplitError::SeparationViolation { .. })
    ));
}

#[test]
fn empty_cut_edge_list_is_refused() {
    assert!(matches!(
        build_cut_loops(&closed_cube(), &[]),
        Err(BridgeSplitError::DamagedCutRim { reason })
            if reason == "no cut edges were generated"
    ));
}

#[test]
fn out_of_range_cut_edge_endpoint_is_refused() {
    for (edge, expected) in [
        ([8, 0], "cut edge start is out of range"),
        ([0, 8], "cut edge end is out of range"),
    ] {
        assert!(matches!(
            build_cut_loops(&closed_cube(), &[edge]),
            Err(BridgeSplitError::Mesh(MeshEditError::MalformedMesh { reason }))
                if reason.as_str() == expected
        ));
    }
}

#[test]
fn provenance_with_wrong_cut_edge_count_is_refused() {
    let lineage = |vertex: u32| VertexLineage {
        key: LineageKey::SourceCorner { vertex, fan: 0 },
        ambiguous: false,
    };
    let provenance = ClipProvenance {
        corner_lineages: Vec::new(),
        cut_edge_lineages: vec![[lineage(0), lineage(1)]],
    };
    let edges = [[0, 1], [1, 2], [2, 0]];

    assert!(matches!(
        build_cut_loops_with_provenance(&closed_cube(), &edges, &provenance),
        Err(BridgeSplitError::Mesh(MeshEditError::MalformedMesh { reason }))
            if reason == "cut edge lineage count does not match generated cut edges"
    ));
}
