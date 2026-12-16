//! Overlap allowance boundaries, normal caps and large-coordinate stability.

use glam::DVec3;

use crate::pairs::{FitBounds, FitRejection, MAX_PAIRS, fit_pairs};

use super::{centre, fit, pose, posed, spread};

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
