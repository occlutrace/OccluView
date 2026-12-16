//! Two-pair frame tests driven by clicked normals.

use glam::{DQuat, DVec3};

use crate::pairs::FitRejection;

use super::{fit, pose, posed};

#[test]
fn two_pairs_with_normals_produce_a_defined_frame() {
    let moving = vec![DVec3::new(0.0, 0.0, 0.0), DVec3::new(6.0, 0.0, 0.0)];
    let moving_normals = vec![DVec3::Z, DVec3::Z];
    let fixed = posed(&moving);
    let fixed_normals: Vec<DVec3> = moving_normals
        .iter()
        .map(|&normal| pose().apply_normal(normal))
        .collect();

    let fit = fit(
        &moving,
        &fixed,
        Some((&moving_normals, &fixed_normals)),
        40.0,
    )
    .unwrap();
    for point in &moving {
        let error = (fit.rigid.apply(*point) - pose().apply(*point)).length();
        assert!(error < 1e-6, "two-pair frame is off by {error}");
    }
}

#[test]
fn two_pair_roll_estimates_are_averaged_without_an_unmeasured_angle_cutoff() {
    let moving = vec![DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0)];
    let moving_normals = vec![DVec3::Z, DVec3::Z];
    let fixed = posed(&moving);
    let second_turn = DQuat::from_axis_angle(DVec3::X, 100.0_f64.to_radians());
    let fixed_normals = vec![
        pose().apply_normal(DVec3::Z),
        pose().apply_normal(second_turn * DVec3::Z),
    ];

    let fit = fit(
        &moving,
        &fixed,
        Some((&moving_normals, &fixed_normals)),
        40.0,
    )
    .unwrap();

    for (moving_normal, fixed_normal) in moving_normals.iter().zip(&fixed_normals) {
        assert!(
            fit.rigid
                .apply_normal(*moving_normal)
                .dot(fixed_normal.normalize())
                > 0.0,
            "the averaged roll must keep both normals in the same hemisphere"
        );
    }
}

#[test]
fn two_pairs_without_normals_are_refused() {
    let moving = vec![DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0)];
    let fixed = posed(&moving);
    let outcome = fit(&moving, &fixed, None, 40.0);
    assert!(
        matches!(outcome, Err(FitRejection::Degenerate { .. })),
        "two points alone cannot determine a rotation, got {outcome:?}"
    );
}

#[test]
fn two_pairs_whose_normal_lies_along_the_segment_are_refused() {
    let moving = vec![DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0)];
    let normals = vec![DVec3::X, DVec3::X];
    let fixed = posed(&moving);
    let fixed_normals: Vec<DVec3> = normals
        .iter()
        .map(|&normal| pose().apply_normal(normal))
        .collect();
    let outcome = fit(&moving, &fixed, Some((&normals, &fixed_normals)), 40.0);
    assert!(
        matches!(outcome, Err(FitRejection::Degenerate { .. })),
        "a normal along the segment leaves the roll free, got {outcome:?}"
    );
}

#[test]
fn two_pairs_with_contradicting_normals_are_refused_as_inconsistent() {
    let moving = vec![DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0)];
    let moving_normals = vec![DVec3::X, DVec3::Z];
    let fixed = posed(&moving);
    let fixed_normals = vec![
        -pose().apply_normal(DVec3::X),
        pose().apply_normal(DVec3::Z),
    ];

    let outcome = fit(
        &moving,
        &fixed,
        Some((&moving_normals, &fixed_normals)),
        40.0,
    );

    assert!(
        matches!(
            outcome,
            Err(FitRejection::Inconsistent { error_mm }) if error_mm > 6.0
        ),
        "clicked normals that contradict the fitted turn must be refused: {outcome:?}"
    );
}

#[test]
fn two_pairs_with_a_zero_second_normal_are_refused() {
    let moving = vec![DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0)];
    let fixed = posed(&moving);
    let moving_normals = vec![DVec3::Z, DVec3::ZERO];
    let fixed_normals = vec![pose().apply_normal(DVec3::Z), DVec3::ZERO];
    let outcome = fit(
        &moving,
        &fixed,
        Some((&moving_normals, &fixed_normals)),
        40.0,
    );
    assert!(
        matches!(outcome, Err(FitRejection::Degenerate { .. })),
        "a zero second normal cannot validate the two-pair frame: {outcome:?}"
    );
}

#[test]
fn two_pairs_with_too_few_normals_are_refused() {
    let moving = vec![DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0)];
    let fixed = posed(&moving);
    let moving_normals = vec![DVec3::Z];
    let fixed_normals = vec![pose().apply_normal(DVec3::Z)];
    let outcome = fit(
        &moving,
        &fixed,
        Some((&moving_normals, &fixed_normals)),
        40.0,
    );
    assert!(
        matches!(outcome, Err(FitRejection::Degenerate { .. })),
        "a short normal slice cannot define the two-pair frame: {outcome:?}"
    );
}

#[test]
fn one_usable_normal_is_enough_for_two_pairs() {
    let moving = vec![DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0)];
    let moving_normals = vec![DVec3::Z, DVec3::X];
    let fixed = posed(&moving);
    let fixed_normals = vec![pose().apply_normal(DVec3::Z), pose().apply_normal(DVec3::X)];
    let fit = fit(
        &moving,
        &fixed,
        Some((&moving_normals, &fixed_normals)),
        40.0,
    )
    .unwrap();
    let error = (fit.rigid.apply(moving[0]) - pose().apply(moving[0])).length();
    assert!(
        error < 1e-6,
        "one usable normal still defines the frame: {error}"
    );
}
