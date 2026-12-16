//! Property tests for hole closure topology.

use occluview_mesh_edit::{EditVertex, MeshEditBuffers, MeshEditOptions, MeshTopology, fill_holes};
use proptest::prelude::*;

fn tetrahedron(scale: f32) -> MeshEditBuffers {
    let vertices = vec![
        EditVertex::at([0.0, 0.0, 0.0]),
        EditVertex::at([scale, 0.0, 0.0]),
        EditVertex::at([0.0, scale, 0.0]),
        EditVertex::at([0.0, 0.0, scale]),
    ];
    MeshEditBuffers {
        vertices,
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        topology: MeshTopology::TriangleMesh,
    }
}

fn closed_manifold(mesh: &MeshEditBuffers) -> bool {
    let mut edges = std::collections::HashMap::<(u32, u32), usize>::new();
    for triangle in mesh.indices.as_chunks::<3>().0 {
        for (left, right) in [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ] {
            *edges.entry((left.min(right), left.max(right))).or_default() += 1;
        }
    }
    edges.values().all(|&count| count == 2)
}

proptest! {
    #[test]
    fn closing_one_tetrahedron_face_keeps_a_closed_manifold(
        scale in 0.25f32..4.0,
        removed_face in 0usize..4,
    ) {
        let mut mesh = tetrahedron(scale);
        let start = removed_face * 3;
        mesh.indices.drain(start..start + 3);
        let options = MeshEditOptions {
            protect_scan_border: false,
            ..MeshEditOptions::default()
        };
        let result = fill_holes(&mesh, None, options);
        prop_assert!(result.is_ok(), "hole fill failed: {result:?}");
        let Ok(result) = result else {
            return Ok(());
        };
        let positions_finite = result
            .mesh
            .vertices
            .iter()
            .all(|vertex| vertex.position.iter().all(|value| value.is_finite()));
        prop_assert!(positions_finite);
        prop_assert!(result.mesh.indices.len().is_multiple_of(3));
        let indices_in_range = result.mesh.indices.iter().all(|&index| {
            usize::try_from(index).is_ok_and(|index| index < result.mesh.vertices.len())
        });
        prop_assert!(indices_in_range);
        prop_assert!(closed_manifold(&result.mesh), "result mesh has an open edge");
    }
}
