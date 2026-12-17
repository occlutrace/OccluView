use super::*;

#[test]
fn condition_estimate_below_the_limit_is_accepted() {
    let transform = [
        1.0, 0.0, 0.0, 0.0, 1.0e-9, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
    ];
    let determinant = checked_placement_determinant(&transform).expect("well-conditioned");
    assert!((determinant - 1.0e-9).abs() < 1.0e-15);
}

#[test]
fn condition_estimate_above_the_limit_is_refused() {
    let transform = [
        1.0, 0.0, 0.0, 0.0, 1.0e-11, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
    ];
    assert!(matches!(
        checked_placement_determinant(&transform),
        Err(RobustCsgError::InvalidTransform { .. })
    ));
}

#[test]
fn non_finite_transformed_position_is_refused() {
    let mesh = RobustMesh {
        positions: vec![[2.0, 0.0, 0.0]],
        indices: Vec::new(),
    };
    let transform = [
        f64::MAX,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
    ];
    assert!(matches!(
        transform_mesh(&mesh, &transform, false),
        Err(RobustCsgError::InvalidTransform { .. })
    ));
}
