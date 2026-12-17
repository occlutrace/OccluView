//! Hidden-displacement bound tests on surfaces with known free directions.

use super::*;

#[test]
fn the_hidden_displacement_bound_recovers_a_known_offset_along_the_blind_mode() {
    const APPLIED_MM: f64 = 0.10;
    /// First-order band: a tenth below to a quarter above the applied offset.
    const BOUND_LOW: f64 = 0.9;
    const BOUND_HIGH: f64 = 1.25;

    let (positions, indices) = sphere(5.0, 120, 60, 0.6);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let seen = observability(
        mesh,
        &index,
        Rigid::IDENTITY,
        &settings(),
        &CancelFlag::new(),
    )
    .unwrap();

    let pose = twist(
        seen.pivot,
        seen.blind_rotation * APPLIED_MM,
        seen.blind_translation * APPLIED_MM,
    );
    let truth = rms_displacement(&positions, pose);
    assert!(
        (truth - APPLIED_MM).abs() < APPLIED_MM * 0.1,
        "the fixture should move by {APPLIED_MM} mm RMS, it moved by {truth}"
    );

    let map = deviation(mesh, &index, pose, &settings(), &CancelFlag::new());
    let reported = deviation_stats(&map, 0.2)
        .summary
        .expect("sphere(5.0, 120, 60, 0.6) clears MIN_MEASURED")
        .rms;
    assert!(
        reported < truth * 0.9,
        "this fixture is supposed to under-report: reported {reported} against {truth}"
    );

    let bound = seen.hidden_displacement_mm(reported);
    assert!(
        bound >= truth * BOUND_LOW,
        "the estimate understated a real displacement: {bound} against {truth}"
    );
    assert!(
        bound <= truth * BOUND_HIGH,
        "the estimate is looser than stated: {bound} against {truth}"
    );
}

#[test]
fn a_free_slide_reports_an_unbounded_hidden_displacement() {
    let (positions, indices) = cylinder(5.0, 24.0, 96, 40);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let seen = observability(
        mesh,
        &index,
        Rigid::IDENTITY,
        &settings(),
        &CancelFlag::new(),
    )
    .unwrap();

    let pose = Rigid::new(DQuat::IDENTITY, DVec3::Z * 0.30);
    let map = deviation(mesh, &index, pose, &settings(), &CancelFlag::new());
    let reported = deviation_stats(&map, 0.2)
        .summary
        .expect("cylinder(5.0, 24.0, 96, 40) clears MIN_MEASURED")
        .rms;

    assert!(
        reported < 0.06,
        "a 0.30 mm axial slide is nearly invisible here: {reported}"
    );
    assert!(
        seen.hidden_displacement_mm(reported) > 0.30,
        "and the bound must not claim otherwise"
    );
}

#[test]
fn a_non_finite_reported_rms_has_an_unbounded_hidden_displacement() {
    let (positions, indices) = sphere(5.0, 120, 60, 0.6);
    let seen = measure(&positions, &indices, Rigid::IDENTITY);
    assert!(seen.worst_sensitivity() > 0.1);
    assert_eq!(seen.hidden_displacement_mm(f64::NAN), f64::INFINITY);
    assert_eq!(seen.hidden_displacement_mm(f64::INFINITY), f64::INFINITY);
}

#[test]
fn a_negative_reported_rms_has_an_unbounded_hidden_displacement() {
    let (positions, indices) = sphere(5.0, 120, 60, 0.6);
    let seen = measure(&positions, &indices, Rigid::IDENTITY);
    assert!(seen.worst_sensitivity() > 0.1);
    let bound = seen.hidden_displacement_mm(1.0);
    assert_eq!(seen.hidden_displacement_mm(-bound), f64::INFINITY);
}

/// Rigid motion turning by `rotation` about `pivot` and translating by
/// `translation`; to first order its displacement is `ω × (p − pivot) + v`.
fn twist(pivot: DVec3, rotation: DVec3, translation: DVec3) -> Rigid {
    let angle = rotation.length();
    let turn = if angle > 0.0 {
        DQuat::from_axis_angle(rotation / angle, angle)
    } else {
        DQuat::IDENTITY
    };
    Rigid::new(turn, pivot + translation - DMat3::from_quat(turn) * pivot)
}

fn rms_displacement(positions: &[f32], pose: Rigid) -> f64 {
    let mut squares = 0.0;
    let mut count = 0usize;
    for point in positions.as_chunks::<3>().0 {
        let local = DVec3::new(
            f64::from(point[0]),
            f64::from(point[1]),
            f64::from(point[2]),
        );
        squares += (pose.apply(local) - local).length_squared();
        count += 1;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "test grid indices and coordinates are small integers"
    )]
    let total = count.max(1) as f64;
    (squares / total).sqrt()
}
