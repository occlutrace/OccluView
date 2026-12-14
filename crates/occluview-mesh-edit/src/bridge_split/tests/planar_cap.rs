use glam::DVec3;

use crate::bridge_split::planar_cap::triangulate_regions;
use crate::{BridgeSplitError, EditVertex, MeshEditBuffers, MeshTopology};

#[test]
fn many_disjoint_cut_loops_are_refused_by_the_containment_budget() {
    // Strictly increasing areas send every loop pair through the containment walk;
    // 1600 loops exceed the 5e6 vertex-test budget before any region is filled.
    const LOOP_COUNT: usize = 1600;
    let mut vertices = Vec::with_capacity(LOOP_COUNT * 4);
    let mut loops = Vec::with_capacity(LOOP_COUNT);
    for index in 0..LOOP_COUNT {
        let first = vertices.len();
        let x = (index % 40) as f32 * 10.0;
        let y = (index / 40) as f32 * 10.0;
        let size = 1.0 + index as f32 * 1.0e-3;
        vertices.extend(
            [
                [x, y, 0.0],
                [x + size, y, 0.0],
                [x + size, y + size, 0.0],
                [x, y + size, 0.0],
            ]
            .into_iter()
            .map(EditVertex::at),
        );
        loops.push(vec![first, first + 1, first + 2, first + 3]);
    }
    let mesh = MeshEditBuffers {
        vertices,
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };

    assert!(matches!(
        triangulate_regions(&mesh, &loops, DVec3::Z),
        Err(BridgeSplitError::CapFailed { reason })
            if reason == "cut loop containment analysis exceeded its work budget"
    ));
}
