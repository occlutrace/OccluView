use crate::bridge_split::rims::build_closed_cut_loops;
use crate::{BridgeSplitError, EditVertex, MeshEditBuffers, MeshTopology};

#[test]
fn surface_recovery_keeps_a_closed_cycle_when_another_path_hits_a_border() {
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
    let loops = build_closed_cut_loops(&mesh, &[[0, 1], [1, 2], [2, 3], [3, 0], [4, 5]])
        .expect("the complete cycle is recoverable");

    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].len(), 4);
}

#[test]
fn surface_recovery_does_not_cap_a_branching_component() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([1.0, 1.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([0.5, 0.5, 0.0]),
        ],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        build_closed_cut_loops(&mesh, &[[0, 1], [1, 2], [2, 3], [3, 0], [0, 4]]),
        Err(BridgeSplitError::DamagedCutRim { reason })
            if reason == "no complete closed cut rim could be recovered"
    ));
}
