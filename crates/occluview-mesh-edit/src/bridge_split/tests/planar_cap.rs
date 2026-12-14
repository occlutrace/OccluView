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

fn flat_mesh(rings: &[[[f32; 2]; 4]]) -> (MeshEditBuffers, Vec<Vec<usize>>) {
    let mut vertices = Vec::new();
    let mut loops = Vec::new();
    for ring in rings {
        let first = vertices.len();
        for point in ring {
            vertices.push(EditVertex::at([point[0], point[1], 0.0]));
        }
        loops.push((first..first + ring.len()).collect());
    }

    (
        MeshEditBuffers {
            vertices,
            indices: Vec::new(),
            topology: MeshTopology::TriangleMesh,
        },
        loops,
    )
}

fn capped_area(mesh: &MeshEditBuffers, indices: &[u32]) -> f64 {
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|face| {
            let [a, b, c] = [face[0], face[1], face[2]].map(|index| {
                DVec3::from_array(mesh.vertices[index as usize].position.map(f64::from))
            });
            (b - a).cross(c - a).length() * 0.5
        })
        .sum()
}

#[test]
fn nested_rim_caps_the_annulus_without_filling_the_hole() {
    let rings = [
        [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]],
        [[1.0, 1.0], [1.0, 3.0], [3.0, 3.0], [3.0, 1.0]],
    ];
    let (mesh, loops) = flat_mesh(&rings);

    let cap = triangulate_regions(&mesh, &loops, DVec3::Z).expect("the annulus caps");

    assert_eq!(cap.accepted_loop_indices.len(), 2);
    assert_eq!(cap.indices.len(), 8 * 3);
    assert!((capped_area(&mesh, &cap.indices) - 12.0).abs() <= 1.0e-6);
}

#[test]
fn rim_inside_a_hole_is_capped_as_a_separate_region() {
    let rings = [
        [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        [[1.0, 1.0], [1.0, 9.0], [9.0, 9.0], [9.0, 1.0]],
        [[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]],
    ];
    let (mesh, loops) = flat_mesh(&rings);

    let cap = triangulate_regions(&mesh, &loops, DVec3::Z).expect("the annulus and island cap");

    assert_eq!(cap.accepted_loop_indices.len(), 3);
    assert_eq!(cap.indices.len(), 10 * 3);
    assert!((capped_area(&mesh, &cap.indices) - 40.0).abs() <= 1.0e-6);
}

#[test]
fn overlapping_rims_without_containment_are_refused() {
    let rings = [
        [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]],
        [[2.0, 0.0], [6.0, 0.0], [6.0, 4.0], [2.0, 4.0]],
    ];
    let (mesh, loops) = flat_mesh(&rings);

    assert!(matches!(
        triangulate_regions(&mesh, &loops, DVec3::Z),
        Err(BridgeSplitError::CapFailed { reason })
            if reason == "cut loops intersect or touch"
    ));
}
