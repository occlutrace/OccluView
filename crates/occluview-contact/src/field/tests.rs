use super::*;

/// A hit at the origin on a surface facing +Z.
fn hit(on_border: bool) -> SurfaceHit {
    SurfaceHit {
        point: DVec3::ZERO,
        normal: DVec3::Z,
        triangle: 0,
        pseudo_normal: DVec3::Z,
        on_border,
    }
}

#[test]
fn oblique_edge_displacement_uses_normal_depth_for_penetration() {
    let penetration = classify(DVec3::new(0.4, 0.0, -0.3), &hit(false), 1.0);
    let gap = classify(DVec3::new(0.4, 0.0, 0.3), &hit(false), 1.0);
    assert!((penetration + 0.3).abs() < 1e-6);
    assert!((gap - 0.5).abs() < 1e-6);
}

#[test]
fn a_border_hit_penetrates_only_close_to_the_normal() {
    // tan(15 deg) = 0.268: 0.26 mm across at 1 mm deep is under the rim, 0.28 mm is past it.
    let under = classify(DVec3::new(0.26, 0.0, -1.0), &hit(true), 2.0);
    let past = classify(DVec3::new(0.28, 0.0, -1.0), &hit(true), 2.0);
    let gap = classify(DVec3::new(0.28, 0.0, 1.0), &hit(true), 2.0);
    assert!((under + 1.0).abs() < 1e-6, "{under}");
    assert_eq!(past.to_bits(), NO_CONTACT_MM.to_bits());
    assert!((f64::from(gap) - 1.038_460).abs() < 1e-5, "{gap}");
}

#[test]
fn a_penetration_beyond_the_f32_range_is_unmeasured() {
    let value = classify(DVec3::new(0.0, 0.0, -f64::MAX), &hit(false), 1.0);
    assert_eq!(value.to_bits(), NO_CONTACT_MM.to_bits());
}

#[test]
fn penetration_starts_only_below_the_penetration_epsilon() {
    let at_epsilon = classify(
        DVec3::new(0.0, 0.0, -f64::from(PENETRATION_EPS_MM)),
        &hit(false),
        1.0,
    );
    let below = classify(
        DVec3::new(0.0, 0.0, -f64::from(PENETRATION_EPS_MM) * 1.001),
        &hit(false),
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
