use super::*;

#[test]
fn signed_zero_positions_share_one_canonical_vertex() {
    let mesh = RobustMesh {
        positions: vec![
            [-0.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        indices: vec![0, 2, 3, 1, 3, 2],
    };

    let (positions, triangles) = canonicalize_mesh(&mesh).expect("canonical mesh");

    assert_eq!(positions.len(), 3);
    assert!(positions.iter().all(|position| {
        position
            .iter()
            .all(|coordinate| !coordinate.is_sign_negative())
    }));
    assert_eq!(triangles, vec![[0, 1, 2], [0, 2, 1]]);
}
