//! Rigid fitting from clicked surface point pairs; lengths in millimeters.
//!
//! Three or more pairs use Horn's method, trimming one outlier at a time, never below three;
//! two pairs need a finite nonzero normal at both points, at least one transverse to the
//! segment. A reflection is never produced.

use glam::{DMat3, DQuat, DVec3};

use crate::Rigid;
use crate::registration::horn_quaternion;

/// Fewest pairs a fit accepts; two pairs need one clicked normal each.
const MIN_PAIRS: usize = 2;

/// Resource cap on manual-fit pairs, not a geometric test.
pub const MAX_PAIRS: usize = 128;

/// Click sets at or below this perpendicular share, or below the off-line RMS floor, are
/// degenerate.
const COLLINEAR_FRACTION: f64 = 1e-6;

/// Smallest accepted off-line RMS spread for a non-collinear click set, in millimeters.
const MIN_OFF_LINE_SPREAD_MM: f64 = 2.0;

/// Inclusive lower bound of the accepted fixed-to-moving pair distance ratio.
const UNIT_RATIO_LOW: f64 = 0.5;

/// Inclusive upper bound of the accepted fixed-to-moving pair distance ratio.
const UNIT_RATIO_HIGH: f64 = 2.0;

/// A pair is dropped only when its miss exceeds this multiple of the rest RMS.
const TRIM_RMS_FACTOR: f64 = 3.0;

/// A pair is dropped only when its miss exceeds this floor, in millimeters.
const TRIM_FLOOR_MM: f64 = 0.05;

/// Absolute cosine at or above which a clicked normal counts as along the segment.
const NORMAL_ALONG_SEGMENT_LIMIT: f64 = 0.99;

/// Lower bound on the largest accepted center separation, in millimeters.
const MIN_OVERLAP_MM: f64 = 1.0;

/// Absolute cosine at or above which the dominant click direction marks a world axis weak.
const WEAK_AXIS_SHARE: f64 = 0.5;

/// Maximum power-iteration count for the dominant click direction.
const POWER_ITERATIONS: usize = 32;

/// A successful fit with its diagnostics.
#[derive(Clone, Debug, PartialEq)]
pub struct PairFit {
    /// Pose mapping moving points onto fixed points.
    pub rigid: Rigid,
    /// RMS residual over surviving pairs, in mm.
    pub pair_rms: f64,
    /// Largest surviving residual, in mm.
    pub max_pair_err: f64,
    /// Indices of dropped pairs, ascending.
    pub rejected: Vec<u32>,
    /// Upper median fixed pair distance over upper median moving pair distance; 1.0 when the
    /// moving median is at most `f64::EPSILON`.
    pub unit_ratio: f64,
}

/// Reason a pair fit was refused, carrying the measured cause.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FitRejection {
    /// More pairs or normals than [`MAX_PAIRS`] allows.
    TooManyPairs {
        /// Largest point or normal count supplied.
        have: usize,
        /// Cap that was exceeded.
        max: usize,
    },
    /// Fewer pairs than a fit needs.
    TooFewPairs {
        /// Number of pairs supplied.
        have: usize,
        /// Smallest accepted count.
        need: usize,
    },
    /// Moving and fixed point counts differ.
    Unpaired {
        /// Number of moving points.
        moving: usize,
        /// Number of fixed points.
        fixed: usize,
    },
    /// Point spread or normals leave some rotation undetermined.
    Degenerate {
        /// Per world axis, whether the dominant click direction is at least half
        /// aligned with it; `[true; 3]` is the sentinel when no direction is available.
        weak_axes: [bool; 3],
    },
    /// Pair spacing ratio lies outside the accepted unit range.
    UnitMismatch {
        /// Upper median fixed pair distance over upper median moving pair distance.
        ratio: f64,
    },
    /// Posed moving and fixed centers are farther apart than the overlap guard accepts.
    Apart {
        /// Center-to-center separation, in mm.
        separation: f64,
        /// Largest accepted center separation, in millimeters.
        allowed: f64,
    },
    /// Input or a computed value is not finite, or a bound diagonal is negative.
    NonFinite,
    /// A clicked moving normal ends up at or beyond perpendicular to its fixed counterpart.
    Inconsistent {
        /// Implied lateral displacement, in mm.
        error_mm: f64,
    },
}

/// Sentinel weak-axis report for a refusal with no usable direction.
const ALL_AXES_WEAK: FitRejection = FitRejection::Degenerate {
    weak_axes: [true, true, true],
};

/// Bounding-box overlap guard; each center and diagonal is in its own mesh's frame.
/// [`fit_pairs`] refuses non-finite centers and negative or non-finite diagonals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitBounds {
    /// Bounding-box center of the moving mesh, in millimeters.
    pub moving_center: DVec3,
    /// Bounding-box diagonal of the moving mesh, in mm.
    pub moving_extent: f64,
    /// Bounding-box center of the fixed mesh, in millimeters.
    pub fixed_center: DVec3,
    /// Bounding-box diagonal of the fixed mesh, in mm.
    pub fixed_extent: f64,
}

impl FitBounds {
    /// Separation and the largest accepted value when the pose leaves the bounds apart;
    /// `Err(NonFinite)` when either is uncomputable.
    fn overlap_violation(&self, rigid: &Rigid) -> Result<Option<(f64, f64)>, FitRejection> {
        let separation = (rigid.apply(self.moving_center) - self.fixed_center).length();
        #[expect(
            clippy::manual_midpoint,
            reason = "preserve established last-bit overlap threshold"
        )]
        let allowed = ((self.moving_extent + self.fixed_extent) * 0.5).max(MIN_OVERLAP_MM);
        // Extent arithmetic can overflow; uncomputable overlap cannot validate.
        if !separation.is_finite() || !allowed.is_finite() {
            return Err(FitRejection::NonFinite);
        }
        Ok((separation > allowed).then_some((separation, allowed)))
    }
}

/// Fits `moving` onto `fixed`; points and bounds are in millimeters. `normals` is
/// `(moving, fixed)` clicked normals, used only for exactly two pairs, and any
/// argument above [`MAX_PAIRS`] is refused before pairing or numeric checks.
///
/// # Errors
/// Returned when count, pairing, finiteness, unit scale, collinearity, normal, or overlap
/// checks fail.
pub fn fit_pairs(
    moving: &[DVec3],
    fixed: &[DVec3],
    normals: Option<(&[DVec3], &[DVec3])>,
    bounds: &FitBounds,
) -> Result<PairFit, FitRejection> {
    let normal_count = normals.map_or(0, |(moving, fixed)| moving.len().max(fixed.len()));
    let have = moving.len().max(fixed.len()).max(normal_count);
    if have > MAX_PAIRS {
        return Err(FitRejection::TooManyPairs {
            have,
            max: MAX_PAIRS,
        });
    }
    if moving.len() != fixed.len() {
        return Err(FitRejection::Unpaired {
            moving: moving.len(),
            fixed: fixed.len(),
        });
    }
    if moving.len() < MIN_PAIRS {
        return Err(FitRejection::TooFewPairs {
            have: moving.len(),
            need: MIN_PAIRS,
        });
    }
    if moving.iter().chain(fixed).any(|point| !point.is_finite()) {
        return Err(FitRejection::NonFinite);
    }
    if !bounds.moving_center.is_finite()
        || !bounds.fixed_center.is_finite()
        || !bounds.moving_extent.is_finite()
        || bounds.moving_extent < 0.0
        || !bounds.fixed_extent.is_finite()
        || bounds.fixed_extent < 0.0
    {
        return Err(FitRejection::NonFinite);
    }

    let unit_ratio = distance_ratio(moving, fixed);
    if !unit_ratio.is_finite() {
        return Err(FitRejection::NonFinite);
    }
    if !(UNIT_RATIO_LOW..=UNIT_RATIO_HIGH).contains(&unit_ratio) {
        return Err(FitRejection::UnitMismatch { ratio: unit_ratio });
    }

    if moving.len() == MIN_PAIRS {
        let rigid = two_pair_frame(moving, fixed, normals)?;
        let residuals = residuals_of(&rigid, moving, fixed, &[0, 1]);
        return complete_fit(rigid, &residuals, Vec::new(), unit_ratio, bounds);
    }

    let mut keep: Vec<usize> = (0..moving.len()).collect();
    let mut rejected: Vec<u32> = Vec::new();
    let mut rigid = horn_fit(moving, fixed, &keep)?;
    // Three pairs determine a rotation without normals, so trimming stops there.
    while keep.len() > 3 {
        let Some(worst) = worst_outlier(moving, fixed, &keep) else {
            break;
        };
        let dropped = keep.remove(worst);
        rejected.push(u32::try_from(dropped).unwrap_or(u32::MAX));
        rigid = horn_fit(moving, fixed, &keep)?;
    }
    rejected.sort_unstable();
    let residuals = residuals_of(&rigid, moving, fixed, &keep);
    complete_fit(rigid, &residuals, rejected, unit_ratio, bounds)
}

fn complete_fit(
    rigid: Rigid,
    residuals: &[f64],
    rejected: Vec<u32>,
    unit_ratio: f64,
    bounds: &FitBounds,
) -> Result<PairFit, FitRejection> {
    if !rigid.is_finite() {
        return Err(FitRejection::NonFinite);
    }
    if let Some((separation, allowed)) = bounds.overlap_violation(&rigid)? {
        return Err(FitRejection::Apart {
            separation,
            allowed,
        });
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a click set has at most MAX_PAIRS pairs"
    )]
    let count = residuals.len().max(1) as f64;
    if residuals.iter().any(|value| !value.is_finite()) {
        return Err(FitRejection::NonFinite);
    }
    let sum_squares: f64 = residuals.iter().map(|value| value * value).sum();
    if !sum_squares.is_finite() {
        return Err(FitRejection::NonFinite);
    }
    let max_pair_err = residuals.iter().copied().fold(0.0, f64::max);
    let pair_rms = (sum_squares / count).sqrt();
    if !pair_rms.is_finite() {
        return Err(FitRejection::NonFinite);
    }
    Ok(PairFit {
        rigid,
        pair_rms,
        max_pair_err,
        rejected,
        unit_ratio,
    })
}

fn horn_fit(moving: &[DVec3], fixed: &[DVec3], keep: &[usize]) -> Result<Rigid, FitRejection> {
    let moving_centroid = centroid(moving, keep);
    let fixed_centroid = centroid(fixed, keep);
    if let Some(rejection) = line_degeneracy(moving, keep, moving_centroid) {
        return Err(rejection);
    }
    if let Some(rejection) = line_degeneracy(fixed, keep, fixed_centroid) {
        return Err(rejection);
    }
    let mut covariance = DMat3::ZERO;
    for &index in keep {
        covariance += outer(
            moving[index] - moving_centroid,
            fixed[index] - fixed_centroid,
        );
    }
    if covariance
        .to_cols_array()
        .iter()
        .any(|value| !value.is_finite())
    {
        return Err(FitRejection::NonFinite);
    }
    let rotation = horn_quaternion(&covariance);
    Ok(Rigid::new(
        rotation,
        fixed_centroid - rotation * moving_centroid,
    ))
}

/// `None` when the clicks are non-collinear; otherwise the refusal names the weak axes.
fn line_degeneracy(points: &[DVec3], keep: &[usize], centroid: DVec3) -> Option<FitRejection> {
    let mut spread = DMat3::ZERO;
    let mut total = 0.0f64;
    for &index in keep {
        let offset = points[index] - centroid;
        spread += outer(offset, offset);
        total += offset.length_squared();
    }
    if !total.is_finite() {
        return Some(FitRejection::NonFinite);
    }
    if total <= f64::MIN_POSITIVE {
        return Some(ALL_AXES_WEAK);
    }
    let direction = dominant_direction(&spread);
    if !direction.is_finite() {
        return Some(FitRejection::NonFinite);
    }
    if direction.length_squared() <= 0.0 {
        return Some(ALL_AXES_WEAK);
    }
    let perpendicular: f64 = keep
        .iter()
        .map(|&index| {
            (points[index] - centroid)
                .reject_from_normalized(direction)
                .length_squared()
        })
        .sum();
    #[expect(
        clippy::cast_precision_loss,
        reason = "a click set has at most MAX_PAIRS pairs"
    )]
    let off_line_rms = (perpendicular / keep.len().max(1) as f64).sqrt();
    if perpendicular > total * COLLINEAR_FRACTION && off_line_rms >= MIN_OFF_LINE_SPREAD_MM {
        return None;
    }
    let weak_axes = [
        direction.dot(DVec3::X).abs() >= WEAK_AXIS_SHARE,
        direction.dot(DVec3::Y).abs() >= WEAK_AXIS_SHARE,
        direction.dot(DVec3::Z).abs() >= WEAK_AXIS_SHARE,
    ];
    Some(FitRejection::Degenerate { weak_axes })
}

fn dominant_direction(spread: &DMat3) -> DVec3 {
    let scale = spread
        .to_cols_array()
        .iter()
        .map(|value| value.abs())
        .fold(0.0, f64::max);
    if !scale.is_finite() || scale <= 0.0 {
        return DVec3::ZERO;
    }
    let scaled = DMat3::from_cols(
        spread.x_axis / scale,
        spread.y_axis / scale,
        spread.z_axis / scale,
    );
    let diagonal = [
        scaled.x_axis.x.abs(),
        scaled.y_axis.y.abs(),
        scaled.z_axis.z.abs(),
    ];
    let mut best = 0usize;
    for index in 1..3 {
        if diagonal[index] > diagonal[best] {
            best = index;
        }
    }
    let mut vector = [DVec3::X, DVec3::Y, DVec3::Z][best];
    for _ in 0..POWER_ITERATIONS {
        let next = scaled * vector;
        if next.length_squared() <= f64::MIN_POSITIVE {
            return vector;
        }
        vector = next.normalize();
    }
    vector
}

fn two_pair_frame(
    moving: &[DVec3],
    fixed: &[DVec3],
    normals: Option<(&[DVec3], &[DVec3])>,
) -> Result<Rigid, FitRejection> {
    let Some((moving_normals, fixed_normals)) = normals else {
        return Err(ALL_AXES_WEAK);
    };
    if moving_normals.len() < MIN_PAIRS || fixed_normals.len() < MIN_PAIRS {
        return Err(ALL_AXES_WEAK);
    }
    if moving_normals
        .iter()
        .chain(fixed_normals)
        .any(|normal| !normal.is_finite())
    {
        return Err(FitRejection::NonFinite);
    }
    if moving_normals
        .iter()
        .chain(fixed_normals)
        .any(|normal| normal.length_squared() <= f64::MIN_POSITIVE)
    {
        return Err(ALL_AXES_WEAK);
    }
    // Both normals estimate the same roll; averaging cuts click error.
    let estimate = |index: usize| -> Option<DQuat> {
        let moving_frame = frame_from_segment(moving[0], moving[1], moving_normals[index]).ok()?;
        let fixed_frame = frame_from_segment(fixed[0], fixed[1], fixed_normals[index]).ok()?;
        Some(DQuat::from_mat3(&(fixed_frame * moving_frame.transpose())).normalize())
    };
    let rotation = match (estimate(0), estimate(1)) {
        (Some(first), Some(second)) => first.slerp(second, 0.5),
        (Some(only), None) | (None, Some(only)) => only,
        (None, None) => return Err(ALL_AXES_WEAK),
    };
    let moving_centroid = (moving[0] + moving[1]) * 0.5;
    let fixed_centroid = (fixed[0] + fixed[1]) * 0.5;
    let rigid = Rigid::new(rotation, fixed_centroid - rotation * moving_centroid);
    for index in 0..MIN_PAIRS {
        let alignment = rigid
            .apply_normal(moving_normals[index].normalize_or_zero())
            .dot(fixed_normals[index].normalize_or_zero());
        if alignment <= 0.0 {
            let angular_error = alignment.clamp(-1.0, 1.0).acos();
            let segment_length = moving[0].distance(moving[1]);
            return Err(FitRejection::Inconsistent {
                error_mm: 2.0 * segment_length * (angular_error * 0.5).sin(),
            });
        }
    }
    Ok(rigid)
}

fn frame_from_segment(start: DVec3, end: DVec3, normal: DVec3) -> Result<DMat3, FitRejection> {
    let along = (end - start).normalize_or_zero();
    let unit_normal = normal.normalize_or_zero();
    if along.length_squared() <= 0.0 || unit_normal.length_squared() <= 0.0 {
        return Err(ALL_AXES_WEAK);
    }
    if along.dot(unit_normal).abs() >= NORMAL_ALONG_SEGMENT_LIMIT {
        return Err(ALL_AXES_WEAK);
    }
    let up = unit_normal
        .reject_from_normalized(along)
        .normalize_or_zero();
    if up.length_squared() <= 0.0 {
        return Err(ALL_AXES_WEAK);
    }
    Ok(DMat3::from_cols(along, up, along.cross(up)))
}

fn centroid(points: &[DVec3], keep: &[usize]) -> DVec3 {
    if keep.is_empty() {
        return DVec3::ZERO;
    }
    let sum = keep
        .iter()
        .fold(DVec3::ZERO, |total, &index| total + points[index]);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a click set has at most MAX_PAIRS pairs"
    )]
    let count = keep.len() as f64;
    sum / count
}

fn outer(left: DVec3, right: DVec3) -> DMat3 {
    DMat3::from_cols(left * right.x, left * right.y, left * right.z)
}

fn residuals_of(rigid: &Rigid, moving: &[DVec3], fixed: &[DVec3], keep: &[usize]) -> Vec<f64> {
    keep.iter()
        .map(|&index| (rigid.apply(moving[index]) - fixed[index]).length())
        .collect()
}

/// Position in `keep` of the outlier whose removal leaves the smallest rest RMS,
/// when its miss clears the floor and three times that RMS.
fn worst_outlier(moving: &[DVec3], fixed: &[DVec3], keep: &[usize]) -> Option<usize> {
    let mut best: Option<(usize, f64, f64)> = None;
    for position in 0..keep.len() {
        let rest: Vec<usize> = keep
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != position)
            .map(|(_, &index)| index)
            .collect();
        let Ok(rigid) = horn_fit(moving, fixed, &rest) else {
            continue;
        };
        let residuals = residuals_of(&rigid, moving, fixed, &rest);
        #[expect(
            clippy::cast_precision_loss,
            reason = "a click set has at most MAX_PAIRS pairs"
        )]
        let rest_rms = (residuals.iter().map(|value| value * value).sum::<f64>()
            / residuals.len() as f64)
            .sqrt();
        let index = keep[position];
        let miss = (rigid.apply(moving[index]) - fixed[index]).length();
        if best.is_none_or(|(_, rms, _)| rest_rms < rms) {
            best = Some((position, rest_rms, miss));
        }
    }
    let (position, rest_rms, miss) = best?;
    (miss > TRIM_FLOOR_MM && miss > rest_rms * TRIM_RMS_FACTOR).then_some(position)
}

/// Upper median fixed pair distance over upper median moving pair distance;
/// 1.0 when the moving median is at most `f64::EPSILON`.
fn distance_ratio(moving: &[DVec3], fixed: &[DVec3]) -> f64 {
    let mut moving_gaps = Vec::new();
    let mut fixed_gaps = Vec::new();
    for left in 0..moving.len() {
        for right in (left + 1)..moving.len() {
            moving_gaps.push(moving[left].distance(moving[right]));
            fixed_gaps.push(fixed[left].distance(fixed[right]));
        }
    }
    let moving_median = upper_median(&mut moving_gaps);
    if !moving_median.is_finite() {
        return f64::NAN;
    }
    if moving_median <= f64::EPSILON {
        return 1.0;
    }
    let fixed_median = upper_median(&mut fixed_gaps);
    if !fixed_median.is_finite() {
        return f64::NAN;
    }
    fixed_median / moving_median
}

/// Upper median: the middle value, or the upper middle for an even count; 0.0 when empty.
fn upper_median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

#[cfg(test)]
mod tests;
