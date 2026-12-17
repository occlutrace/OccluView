use super::*;

#[test]
fn a_zero_covariance_yields_the_identity_rotation() {
    assert_eq!(horn_quaternion(&DMat3::ZERO), DQuat::IDENTITY);
}

#[test]
fn rescaling_the_covariance_keeps_its_rotation() {
    use glam::DVec3;

    let truth = DQuat::from_axis_angle(DVec3::new(0.2, 0.5, 0.7).normalize(), 1.1);
    let covariance =
        DMat3::from_diagonal(DVec3::new(1., 2., 3.)) * DMat3::from_quat(truth.conjugate());
    for scale in [1., 1.0e-300, 4.0e307] {
        let found = horn_quaternion(&(covariance * scale));
        assert!(
            found.dot(truth).abs() > 0.999_999,
            "scale {scale}: {found:?} vs {truth:?}"
        );
    }
}
