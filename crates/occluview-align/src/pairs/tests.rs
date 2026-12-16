//! Pair-fit tests: pose recovery, outlier trimming, validation refusals, and the overlap guard.

use glam::{DMat3, DQuat, DVec3};

use crate::Rigid;
use crate::pairs::{FitBounds, FitRejection, MAX_PAIRS, PairFit, fit_pairs};

fn pose() -> Rigid {
    Rigid::new(
        DQuat::from_axis_angle(DVec3::new(0.2, 0.9, -0.3).normalize(), 0.41),
        DVec3::new(2.0, -1.0, 0.75),
    )
}

fn spread() -> Vec<DVec3> {
    vec![
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(10.0, 0.0, 1.0),
        DVec3::new(0.0, 9.0, -2.0),
        DVec3::new(7.0, 8.0, 5.0),
    ]
}

fn centre(points: &[DVec3]) -> DVec3 {
    if points.is_empty() {
        return DVec3::ZERO;
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "a click set has at most MAX_PAIRS points and fits f64 exactly"
    )]
    let count = points.len() as f64;
    points.iter().fold(DVec3::ZERO, |sum, point| sum + *point) / count
}

/// Fit `moving` onto `fixed` with each side's point centroid as its bounds
/// center and `extent`, in millimeters, as both bounding diagonals.
fn fit(
    moving: &[DVec3],
    fixed: &[DVec3],
    normals: Option<(&[DVec3], &[DVec3])>,
    extent: f64,
) -> Result<PairFit, FitRejection> {
    fit_pairs(
        moving,
        fixed,
        normals,
        &FitBounds {
            moving_center: centre(moving),
            moving_extent: extent,
            fixed_center: centre(fixed),
            fixed_extent: extent,
        },
    )
}

fn posed(points: &[DVec3]) -> Vec<DVec3> {
    points.iter().map(|&point| pose().apply(point)).collect()
}

#[test]
fn four_clean_pairs_recover_the_transform() {
    let moving = spread();
    let fixed = posed(&moving);
    let fit = fit(&moving, &fixed, None, 40.0).unwrap();
    for point in &moving {
        let error = (fit.rigid.apply(*point) - pose().apply(*point)).length();
        assert!(error < 1e-9, "recovered pose is off by {error}");
    }
    assert!(fit.pair_rms < 1e-9);
    assert!(fit.rejected.is_empty());
}

#[test]
fn three_pairs_are_enough() {
    let moving = spread()[..3].to_vec();
    let fixed = posed(&moving);
    let fit = fit(&moving, &fixed, None, 40.0).unwrap();
    assert!(fit.pair_rms < 1e-9);
}

#[test]
fn a_pair_fit_keeps_large_residuals_as_diagnostics_for_surface_refinement() {
    let moving = spread()[..3].to_vec();
    let mut fixed = posed(&moving);
    fixed[2] += DVec3::new(0.0, 0.0, 10.0);

    let fit = fit(&moving, &fixed, None, 40.0).unwrap();

    assert!(fit.max_pair_err > 1.0, "the diagnostic was {fit:?}");
    assert!(fit.pair_rms.is_finite());
}

#[test]
fn fewer_than_two_pairs_is_refused() {
    let outcome = fit(&[DVec3::ZERO], &[DVec3::ONE], None, 40.0);
    assert!(
        matches!(outcome, Err(FitRejection::TooFewPairs { have: 1, need: 2 })),
        "expected TooFewPairs, got {outcome:?}"
    );
}

#[test]
fn more_than_the_pair_limit_is_refused_before_point_validation() {
    let points = vec![DVec3::splat(f64::NAN); MAX_PAIRS + 1];
    let bounds = FitBounds {
        moving_center: DVec3::ZERO,
        moving_extent: 1.0,
        fixed_center: DVec3::ZERO,
        fixed_extent: 1.0,
    };

    assert_eq!(
        fit_pairs(&points, &points, None, &bounds),
        Err(FitRejection::TooManyPairs {
            have: MAX_PAIRS + 1,
            max: MAX_PAIRS,
        })
    );
}

#[test]
fn oversized_normal_arrays_are_rejected_before_numeric_scans() {
    let points = [DVec3::ZERO, DVec3::X];
    let normals = vec![DVec3::splat(f64::NAN); MAX_PAIRS + 1];
    assert!(matches!(
        fit(&points, &points, Some((&normals, &[DVec3::Z; 2])), 10.0),
        Err(FitRejection::TooManyPairs { have, max })
            if have == MAX_PAIRS + 1 && max == MAX_PAIRS
    ));
}

#[test]
fn collinear_pairs_are_refused_with_a_weak_axis() {
    let moving: Vec<DVec3> = (0..5).map(|k| DVec3::new(f64::from(k), 0.0, 0.0)).collect();
    let fixed = posed(&moving);
    let outcome = fit(&moving, &fixed, None, 40.0);
    match outcome {
        Err(FitRejection::Degenerate { weak_axes }) => {
            assert!(weak_axes[0], "a line along x leaves rotation about x free");
        }
        other => panic!("expected Degenerate, got {other:?}"),
    }
}

#[test]
fn coincident_pairs_are_refused_with_every_axis_weak() {
    let points = vec![DVec3::new(2.0, -1.0, 0.75); 3];
    let outcome = fit(&points, &points, None, 40.0);
    assert_eq!(
        outcome,
        Err(FitRejection::Degenerate {
            weak_axes: [true, true, true]
        })
    );
}

#[test]
fn a_unit_mismatch_is_reported_not_fitted() {
    let moving = spread();
    let fixed: Vec<DVec3> = moving
        .iter()
        .map(|&point| pose().apply(point * 10.0))
        .collect();
    let outcome = fit(&moving, &fixed, None, 400.0);
    match outcome {
        Err(FitRejection::UnitMismatch { ratio }) => {
            assert!((ratio - 10.0).abs() < 0.5, "ratio was {ratio}");
        }
        other => panic!("expected UnitMismatch, got {other:?}"),
    }
}

#[test]
fn pair_spacing_ratio_bounds_are_inclusive() {
    let moving = spread();
    for scale in [0.5, 2.0] {
        let fixed: Vec<DVec3> = moving.iter().map(|point| *point * scale).collect();
        let fit = fit(&moving, &fixed, None, 40.0).unwrap();
        assert!(
            (fit.unit_ratio - scale).abs() < 1e-12,
            "ratio was {}",
            fit.unit_ratio
        );
    }
    for scale in [0.4, 2.1] {
        let fixed: Vec<DVec3> = moving.iter().map(|point| *point * scale).collect();
        assert!(
            matches!(
                fit(&moving, &fixed, None, 40.0),
                Err(FitRejection::UnitMismatch { .. })
            ),
            "scale {scale} must be outside the accepted ratio"
        );
    }
}

#[test]
fn one_bad_pair_is_rejected_and_the_rest_still_fit() {
    let mut moving = spread();
    moving.push(DVec3::new(3.0, 3.0, 3.0));
    let mut fixed = posed(&moving);
    let last = fixed.len() - 1;
    fixed[last] += DVec3::new(12.0, -9.0, 7.0);

    let fit = fit(&moving, &fixed, None, 40.0).unwrap();
    assert_eq!(fit.rejected, vec![u32::try_from(last).unwrap()]);
    let error = (fit.rigid.apply(moving[0]) - pose().apply(moving[0])).length();
    assert!(error < 1e-6, "the outlier leaked into the fit: {error}");
}

#[test]
fn a_clean_fit_rejects_nothing_even_at_floating_point_noise() {
    let moving = spread();
    let fixed = posed(&moving);
    let fit = fit(&moving, &fixed, None, 40.0).unwrap();
    assert!(
        fit.rejected.is_empty(),
        "residual noise must not look like an outlier: {:?}",
        fit.rejected
    );
}

#[test]
fn a_reflection_is_never_returned() {
    let moving = spread();
    let mirrored: Vec<DVec3> = moving
        .iter()
        .map(|point| DVec3::new(-point.x, point.y, point.z))
        .collect();
    let fit = fit(&moving, &mirrored, None, 40.0)
        .expect("four non-collinear mirrored pairs are still fitted");
    let basis = DMat3::from_quat(fit.rigid.rotation);
    assert!(
        basis.determinant() > 0.0,
        "a reflection escaped the fit: {}",
        basis.determinant()
    );
}

#[test]
fn a_fit_that_throws_the_scan_clear_of_its_partner_is_refused() {
    let moving = spread();
    let fixed: Vec<DVec3> = moving
        .iter()
        .map(|&point| point + DVec3::new(300.0, 0.0, 0.0))
        .collect();
    let bounds = FitBounds {
        moving_center: centre(&moving),
        moving_extent: 40.0,
        fixed_center: centre(&moving),
        fixed_extent: 40.0,
    };

    let outcome = fit_pairs(&moving, &fixed, None, &bounds);

    match outcome {
        Err(FitRejection::Apart {
            separation,
            allowed,
        }) => assert!(separation > allowed, "{separation} should exceed {allowed}"),
        other => panic!("expected Apart, got {other:?}"),
    }
}

#[test]
fn turning_a_scan_over_where_it_stands_is_not_a_runaway() {
    const EXTENT: f64 = 88.23;
    let content = DVec3::new(3.0, -17.51, 68.53);
    let axis = content.cross(DVec3::X).normalize();
    let over = DQuat::from_axis_angle(axis, std::f64::consts::PI);
    let landing = content + DVec3::new(2.0, 1.0, 0.5);
    let truth = Rigid::new(over, landing - over * content);

    let moving: Vec<DVec3> = spread().iter().map(|point| *point + content).collect();
    let fixed: Vec<DVec3> = moving.iter().map(|point| truth.apply(*point)).collect();
    let bounds = FitBounds {
        moving_center: content,
        moving_extent: EXTENT,
        fixed_center: landing,
        fixed_extent: EXTENT,
    };

    let outcome = fit_pairs(&moving, &fixed, None, &bounds);

    let travelled = (truth.apply(content) - content).length();
    assert!(
        travelled < 3.0,
        "the scan should barely move, got {travelled}"
    );
    assert!(
        outcome.is_ok(),
        "the scan travels {travelled:.1} mm and lands on its partner, \
         yet the fit was refused: {outcome:?}"
    );
}

#[test]
fn where_the_file_puts_its_zero_does_not_change_the_verdict() {
    const EXTENT: f64 = 88.23;
    let moving = spread();
    let fixed = posed(&moving);

    for zero in [0.0, 70.0, 400.0, 2000.0] {
        let elsewhere = DVec3::new(3.0, -17.51, 68.53).normalize_or_zero() * zero;
        let shifted: Vec<DVec3> = moving.iter().map(|point| *point + elsewhere).collect();
        let bounds = FitBounds {
            moving_center: centre(&shifted),
            moving_extent: EXTENT,
            fixed_center: centre(&fixed),
            fixed_extent: EXTENT,
        };

        let outcome = fit_pairs(&shifted, &fixed, None, &bounds);

        assert!(
            outcome.is_ok(),
            "the same registration was refused with the file's zero {zero} mm away: {outcome:?}"
        );
    }
}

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

#[test]
fn non_finite_input_is_refused() {
    let moving = vec![
        DVec3::new(f64::NAN, 0.0, 0.0),
        DVec3::ONE,
        DVec3::X,
        DVec3::Y,
    ];
    let outcome = fit(&moving, &spread(), None, 40.0);
    assert!(
        matches!(outcome, Err(FitRejection::NonFinite)),
        "expected NonFinite, got {outcome:?}"
    );
}

#[test]
fn non_finite_two_pair_normals_are_refused() {
    let moving = vec![DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0)];
    let fixed = posed(&moving);
    let moving_normals = vec![DVec3::new(f64::NAN, 0.0, 1.0), DVec3::Z];
    let fixed_normals = vec![pose().apply_normal(DVec3::Z), pose().apply_normal(DVec3::Z)];
    let outcome = fit(
        &moving,
        &fixed,
        Some((&moving_normals, &fixed_normals)),
        40.0,
    );
    assert!(
        matches!(outcome, Err(FitRejection::NonFinite)),
        "a non-finite clicked normal must be refused, got {outcome:?}"
    );
}

#[test]
fn non_finite_bounds_are_refused_before_overlap_can_be_claimed() {
    let moving = spread();
    let fixed = posed(&moving);
    let bounds = FitBounds {
        moving_center: DVec3::new(f64::NAN, 0.0, 0.0),
        moving_extent: 40.0,
        fixed_center: centre(&fixed),
        fixed_extent: 40.0,
    };

    let outcome = fit_pairs(&moving, &fixed, None, &bounds);

    assert_eq!(outcome, Err(FitRejection::NonFinite));
}

#[test]
fn overflowing_bounds_are_refused_before_overlap_can_be_claimed() {
    let points = spread();
    for bounds in [
        FitBounds {
            moving_center: DVec3::splat(1e200),
            moving_extent: 40.0,
            fixed_center: DVec3::splat(-1e200),
            fixed_extent: 40.0,
        },
        FitBounds {
            moving_center: DVec3::ZERO,
            moving_extent: f64::MAX,
            fixed_center: DVec3::ZERO,
            fixed_extent: f64::MAX,
        },
    ] {
        assert_eq!(
            fit_pairs(&points, &points, None, &bounds),
            Err(FitRejection::NonFinite),
            "uncomputable overlap cannot validate a pose: {bounds:?}"
        );
    }
}

#[test]
fn overflowing_pair_distances_are_refused_as_non_finite() {
    let moving = vec![
        DVec3::new(1e308, 0.0, 0.0),
        DVec3::new(-1e308, 0.0, 0.0),
        DVec3::new(0.0, 1e308, 0.0),
        DVec3::new(0.0, -1e308, 0.0),
    ];
    let bounds = FitBounds {
        moving_center: DVec3::ZERO,
        moving_extent: 1e300,
        fixed_center: DVec3::ZERO,
        fixed_extent: 1e300,
    };
    assert_eq!(
        fit_pairs(&moving, &moving, None, &bounds),
        Err(FitRejection::NonFinite)
    );
}

#[test]
fn mismatched_lengths_are_refused_rather_than_truncated() {
    let outcome = fit(&spread(), &spread()[..2], None, 40.0);
    assert!(
        matches!(
            outcome,
            Err(FitRejection::Unpaired {
                moving: 4,
                fixed: 2
            })
        ),
        "silently dropping a clicked point would be worse than refusing, got {outcome:?}"
    );
}

#[test]
fn the_fit_is_bit_identical_across_repeats() {
    let moving = spread();
    let fixed = posed(&moving);
    let first = fit(&moving, &fixed, None, 40.0).unwrap();
    let second = fit(&moving, &fixed, None, 40.0).unwrap();
    assert_eq!(
        first.rigid.translation.to_array(),
        second.rigid.translation.to_array()
    );
    assert_eq!(
        first.rigid.rotation.to_array(),
        second.rigid.rotation.to_array()
    );
    assert_eq!(first.rejected, second.rejected);
}

#[test]
fn collinear_fixed_clicks_are_refused_like_collinear_moving_ones() {
    let moving = spread();
    let fixed: Vec<DVec3> = (0..4)
        .map(|step| DVec3::new(f64::from(step) * 3.0, 0.0, 0.0))
        .collect();

    let outcome = fit(&moving, &fixed, None, 40.0);

    assert!(
        matches!(outcome, Err(FitRejection::Degenerate { .. })),
        "a line of fixed clicks determines no rotation, got {outcome:?}"
    );
}

#[test]
fn one_wild_click_is_an_outlier_not_a_unit_problem() {
    let mut moving = spread();
    moving.extend([
        DVec3::new(3.0, 2.0, -4.0),
        DVec3::new(-5.0, 4.0, 2.0),
        DVec3::new(8.0, -6.0, -3.0),
    ]);
    let mut fixed = posed(&moving);
    fixed[6] += DVec3::new(60.0, 0.0, 0.0);

    let fit = fit(&moving, &fixed, None, 40.0).unwrap();

    assert_eq!(fit.rejected, vec![6], "the wild click is the one to drop");
    assert!(fit.pair_rms < 1e-6, "the surviving pairs fit cleanly");
}

#[test]
fn the_overlap_allowance_sits_exactly_at_touching_spheres() {
    let points = spread();
    let bounds_at = |gap: f64, extent: f64| FitBounds {
        moving_center: centre(&points),
        moving_extent: extent,
        fixed_center: centre(&points) + DVec3::X * gap,
        fixed_extent: extent,
    };

    assert!(
        fit_pairs(&points, &points, None, &bounds_at(39.9, 40.0)).is_ok(),
        "just inside touching must pass"
    );
    assert!(
        fit_pairs(
            &points,
            &points,
            None,
            &FitBounds {
                moving_center: DVec3::ZERO,
                moving_extent: 40.0,
                fixed_center: DVec3::X * 40.0,
                fixed_extent: 40.0,
            },
        )
        .is_ok(),
        "touching bounds are still within the overlap allowance"
    );
    assert!(
        matches!(
            fit_pairs(&points, &points, None, &bounds_at(40.1, 40.0)),
            Err(FitRejection::Apart { .. })
        ),
        "just outside touching must be refused"
    );
    assert!(
        fit_pairs(&points, &points, None, &bounds_at(0.9, 0.2)).is_ok(),
        "tiny scans judge against the floor, not their own size"
    );
    assert!(
        matches!(
            fit_pairs(&points, &points, None, &bounds_at(1.1, 0.2)),
            Err(FitRejection::Apart { .. })
        ),
        "past the floor is a miss even for tiny scans"
    );
}

#[test]
fn negative_bounds_extent_is_refused_as_non_finite() {
    let moving = spread();
    let fixed = posed(&moving);
    for bounds in [
        FitBounds {
            moving_center: centre(&moving),
            moving_extent: -1.0,
            fixed_center: centre(&fixed),
            fixed_extent: 40.0,
        },
        FitBounds {
            moving_center: centre(&moving),
            moving_extent: 40.0,
            fixed_center: centre(&fixed),
            fixed_extent: -1.0,
        },
    ] {
        assert_eq!(
            fit_pairs(&moving, &fixed, None, &bounds),
            Err(FitRejection::NonFinite),
            "a negative bound diagonal cannot validate a pose: {bounds:?}"
        );
    }
}

#[test]
fn normals_of_exactly_the_pair_limit_are_accepted() {
    let moving = vec![DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0)];
    let fixed = posed(&moving);
    let moving_normals = vec![DVec3::Z; MAX_PAIRS];
    let fixed_normals = vec![pose().apply_normal(DVec3::Z); MAX_PAIRS];
    let outcome = fit(
        &moving,
        &fixed,
        Some((&moving_normals, &fixed_normals)),
        40.0,
    );
    assert!(
        outcome.is_ok(),
        "a normal array at the cap must be accepted: {outcome:?}"
    );
}

#[test]
fn large_click_coordinates_keep_their_fit() {
    let scale = 1.0e100;
    let moving: Vec<DVec3> = spread().iter().map(|point| *point * scale).collect();
    let bounds = FitBounds {
        moving_center: centre(&moving),
        moving_extent: 40.0 * scale,
        fixed_center: centre(&moving),
        fixed_extent: 40.0 * scale,
    };
    let outcome = fit_pairs(&moving, &moving, None, &bounds);
    assert!(
        outcome.is_ok(),
        "a uniformly scaled click set must stay non-collinear: {outcome:?}"
    );
}
