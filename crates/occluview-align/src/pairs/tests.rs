//! Pair-fit tests split by scenario: fit outcomes, outlier trimming, two-pair frames,
//! numeric refusals and overlap limits.

use glam::{DQuat, DVec3};

use crate::Rigid;
use crate::pairs::{FitBounds, FitRejection, PairFit, fit_pairs};

mod fit_outcomes;
mod numeric_refusals;
mod overlap_limits;
mod trimming_and_pose;
mod two_pair;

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
