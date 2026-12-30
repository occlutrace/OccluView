use super::*;

#[test]
fn count_converts_exactly_up_to_two_to_the_twenty_four() {
    assert_eq!(count_as_f32(0), 0.0);
    assert_eq!(count_as_f32((1 << 24) - 1), 16_777_215.0);
    assert_eq!(count_as_f32(1 << 24), 16_777_216.0);
    assert_eq!(count_as_f32((1 << 24) + 1), 16_777_216.0);
}

#[test]
fn count_conversion_matches_the_f32_cast_through_u32_max() {
    for count in [
        0_usize,
        1,
        255,
        256,
        65_535,
        (1 << 24) - 1,
        1 << 24,
        (1 << 24) + 1,
        (1 << 24) + 3,
        u32::MAX as usize,
    ] {
        assert_eq!(count_as_f32(count), count as f32);
    }
}

#[test]
fn basis_from_normal_returns_a_right_handed_orthonormal_pair() {
    for normal in [Vec3::X, -Vec3::X, Vec3::Z] {
        let (u, v) = basis_from_normal(normal);
        assert!((u.length() - 1.0).abs() < 1e-6);
        assert!((v.length() - 1.0).abs() < 1e-6);
        assert!(u.dot(v).abs() < 1e-6);
        assert!(u.dot(normal).abs() < 1e-6);
        assert!(v.dot(normal).abs() < 1e-6);
        assert!((u.cross(v) - normal).length() < 1e-6);
    }
}

#[test]
fn basis_from_normal_returns_a_nan_basis_for_a_zero_normal() {
    let (u, v) = basis_from_normal(Vec3::ZERO);
    assert!(u.to_array().iter().all(|value| value.is_nan()));
    assert!(v.to_array().iter().all(|value| value.is_nan()));
}

#[test]
fn audit_mesh_edit_075_1_basis_from_normal_handles_a_scaled_x_normal() {
    let normal = Vec3::new(0.5, 0.0, 0.0);
    let (u, v) = basis_from_normal(normal);
    assert!(
        (u.length() - 1.0).abs() < 1e-6,
        "the doc promises a unit u for a nonzero normal, got {u:?}"
    );
    assert!(
        (u.cross(v) - normal).length() < 1e-6,
        "the doc promises u x v = normal, got {v:?}"
    );
}

#[test]
fn finite_f64_to_f32_narrows_and_overflows_above_f32_range() {
    assert_eq!(finite_f64_to_f32(0.5), 0.5);
    assert_eq!(finite_f64_to_f32(f64::from(f32::MAX)), f32::MAX);
    assert_eq!(finite_f64_to_f32(1.0e300), f32::INFINITY);
}
