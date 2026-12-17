use super::*;

#[test]
fn oblique_edge_displacement_uses_normal_depth_for_penetration() {
    let normal = DVec3::Z;
    let penetration = classify(DVec3::new(0.4, 0.0, -0.3), normal, 1.0);
    let gap = classify(DVec3::new(0.4, 0.0, 0.3), normal, 1.0);
    assert!((penetration + 0.3).abs() < 1e-6);
    assert!((gap - 0.5).abs() < 1e-6);
}

#[test]
fn a_penetration_beyond_the_f32_range_is_unmeasured() {
    let value = classify(DVec3::new(0.0, 0.0, -f64::MAX), DVec3::Z, 1.0);
    assert_eq!(value.to_bits(), NO_CONTACT_MM.to_bits());
}

#[test]
fn penetration_starts_only_below_the_penetration_epsilon() {
    let normal = DVec3::Z;
    let at_epsilon = classify(
        DVec3::new(0.0, 0.0, -f64::from(PENETRATION_EPS_MM)),
        normal,
        1.0,
    );
    let below = classify(
        DVec3::new(0.0, 0.0, -f64::from(PENETRATION_EPS_MM) * 1.001),
        normal,
        1.0,
    );
    assert!((f64::from(at_epsilon) - f64::from(PENETRATION_EPS_MM)).abs() < 1e-9);
    assert!((f64::from(below) + f64::from(PENETRATION_EPS_MM) * 1.001).abs() < 1e-9);
}

#[test]
fn a_cancelled_probe_skips_every_vertex_query() {
    let target = [0.0_f32, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0, 0.0];
    let index = SurfaceIndex::build(Soup {
        positions: &target,
        indices: &[0, 1, 2],
        mask: None,
    })
    .unwrap();
    let positions = [
        2.0_f32, 2.0, 0.1, 3.0, 3.0, 0.1, 4.0, 4.0, 0.1, 5.0, 5.0, 0.1,
    ];
    let cancel = CancelFlag::new();
    cancel.cancel();
    let measured = probe(&positions, &index, SEARCH_RADIUS_MM, &cancel);
    assert!(
        measured.iter().all(|value| *value == NO_CONTACT_MM),
        "a cancelled probe must not measure vertices: {measured:?}"
    );
}
