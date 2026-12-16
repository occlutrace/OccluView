//! Numeric validation refusals, deterministic repeats and outlier diagnostics.

use glam::DVec3;

use crate::pairs::{FitBounds, FitRejection, fit_pairs};

use super::{centre, fit, pose, posed, spread};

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
