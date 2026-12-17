use super::Rigid;
use glam::{Affine3A, DQuat, DVec3, Mat3, Vec3};

fn sample() -> Rigid {
    Rigid::new(
        DQuat::from_axis_angle(DVec3::new(0.3, -0.5, 0.8).normalize(), 0.73),
        DVec3::new(1.5, -2.25, 3.125),
    )
}

#[test]
fn applying_the_inverse_returns_the_original_point() {
    let pose = sample();
    let point = DVec3::new(0.31, 0.42, -0.53);
    let back = pose.inverse().apply(pose.apply(point));
    assert!(
        (back - point).length() < 1e-12,
        "round trip drifted: {back:?}"
    );
}

#[test]
fn composing_with_the_inverse_is_the_identity() {
    let pose = sample();
    let identity = pose.compose(&pose.inverse());
    let point = DVec3::new(-4.0, 7.0, 0.5);
    assert!((identity.apply(point) - point).length() < 1e-12);
}

#[test]
fn compose_matches_sequential_application() {
    let first = sample();
    let second = Rigid::new(
        DQuat::from_axis_angle(DVec3::X, -0.4),
        DVec3::new(-1.0, 2.0, 0.0),
    );
    let point = DVec3::new(2.0, -3.0, 4.0);
    let composed = second.compose(&first).apply(point);
    let stepwise = second.apply(first.apply(point));
    assert!((composed - stepwise).length() < 1e-12);
}

#[test]
fn a_normal_is_rotated_but_not_translated() {
    let pose = sample();
    let normal = DVec3::new(0.0, 0.0, 1.0);
    let rotated = pose.apply_normal(normal);
    assert!((rotated.length() - 1.0).abs() < 1e-12);
    assert!((rotated - (pose.apply(normal) - pose.apply(DVec3::ZERO))).length() < 1e-12);
}

#[test]
fn affine_round_trip_survives_f32_precision() {
    let pose = sample();
    let back = Rigid::from_affine(&pose.to_affine());
    assert!(
        back.is_some(),
        "a rigid pose must convert back from its affine"
    );
    if let Some(back) = back {
        let point = DVec3::new(5.0, -6.0, 7.0);
        assert!((back.apply(point) - pose.apply(point)).length() < 1e-4);
    }
}

#[test]
fn from_affine_rejects_a_scaled_transform() {
    let scaled = Affine3A::from_scale(Vec3::splat(2.0));
    assert!(Rigid::from_affine(&scaled).is_none());
}

#[test]
fn from_affine_rejects_a_mirror_and_a_non_orthogonal_basis() {
    let mirror = Affine3A::from_mat3(Mat3::from_diagonal(Vec3::new(-1.0, 1.0, 1.0)));
    assert!(
        Rigid::from_affine(&mirror).is_none(),
        "a mirror is not a rigid pose"
    );
    let angle = 0.01_f32;
    let sheared = Affine3A::from_mat3(Mat3::from_cols(
        Vec3::X,
        Vec3::new(angle.sin(), angle.cos(), 0.0),
        Vec3::Z,
    ));
    assert!(
        Rigid::from_affine(&sheared).is_none(),
        "axes 10 mrad apart are not orthogonal"
    );
}

#[test]
fn from_affine_rejects_a_non_finite_translation() {
    let broken = Affine3A::from_translation(Vec3::new(f32::NAN, 0.0, 0.0));
    assert!(Rigid::from_affine(&broken).is_none());
}

#[test]
fn a_non_finite_pose_is_reported() {
    let broken = Rigid::new(DQuat::IDENTITY, DVec3::new(f64::NAN, 0.0, 0.0));
    assert!(!broken.is_finite());
}

#[test]
fn a_non_finite_rotation_component_is_reported() {
    for component in 0..4 {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut values = [0.0; 4];
            values[component] = bad;
            let broken = Rigid {
                rotation: DQuat::from_array(values),
                translation: DVec3::ZERO,
            };
            assert!(!broken.is_finite());
        }
    }
}
