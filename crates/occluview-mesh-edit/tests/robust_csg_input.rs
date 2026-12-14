//! Robust-CSG malformed-input tests (feature `robust-csg`).

#![cfg(feature = "robust-csg")]

use occluview_mesh_edit::robust::{prepare_robust_solid, RobustCsgError, RobustMesh};

#[test]
fn prepare_rejects_empty_non_finite_and_out_of_range_meshes() {
    let cases = [
        (
            "empty",
            RobustMesh {
                positions: Vec::new(),
                indices: Vec::new(),
            },
        ),
        (
            "out of range",
            RobustMesh {
                positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                indices: vec![0, 1, 3],
            },
        ),
        (
            "non-finite",
            RobustMesh {
                positions: vec![[f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                indices: vec![0, 1, 2],
            },
        ),
    ];

    for (case, mesh) in cases {
        assert!(
            matches!(
                prepare_robust_solid(&mesh),
                Err(RobustCsgError::InvalidInput { .. })
            ),
            "case {case}"
        );
    }
}
