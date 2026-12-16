//! Basic fit outcomes: pose recovery, input bounds, unit mismatch and degenerate pairs.

use glam::DVec3;

use crate::pairs::{FitBounds, FitRejection, MAX_PAIRS, fit_pairs};

use super::{fit, pose, posed, spread};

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
