//! Rigid fitting from clicked surface point pairs.
//!
//! Three or more pairs use Horn's fit; two pairs use the clicked normals.

use glam::{DMat3, DQuat, DVec3};

use crate::registration::horn::horn_quaternion;
use crate::Rigid;

const MIN_PAIRS: usize = 2;

/// Upper bound on manual-fit pairs. A resource limit, not a geometric test.
pub const MAX_PAIRS: usize = 128;

/// Spread share below which the points count as collinear.
const COLLINEAR_FRACTION: f64 = 1e-6;

/// Minimum RMS distance from the best-fit line, in mm.
const MIN_OFF_LINE_SPREAD_MM: f64 = 2.0;

const UNIT_RATIO_LOW: f64 = 0.5;
const UNIT_RATIO_HIGH: f64 = 2.0;

const TRIM_RMS_FACTOR: f64 = 3.0;

/// Absolute residual floor for trimming, in millimetres.
const TRIM_FLOOR_MM: f64 = 0.05;

/// Cosine above which a normal counts as parallel to the segment.
const NORMAL_ALONG_SEGMENT_LIMIT: f64 = 0.99;

/// Minimum overlap allowance for degenerate or very small bounds, in mm.
const MIN_OVERLAP_MM: f64 = 1.0;

const WEAK_AXIS_SHARE: f64 = 0.5;

const POWER_ITERATIONS: usize = 32;

/// A successful fit with the diagnostics the UI reports.
#[derive(Clone, Debug, PartialEq)]
pub struct PairFit {
    pub rigid: Rigid,
    /// RMS residual over the pairs that survived trimming, in mm.
    pub pair_rms: f64,
    /// Largest surviving residual, in mm.
    pub max_pair_err: f64,
    /// Indices of pairs dropped as outliers, ascending.
    pub rejected: Vec<u32>,
    /// Median fixed pairwise distance over median moving pairwise distance.
    pub unit_ratio: f64,
}

/// Why a fit is refused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FitRejection {
    /// More pairs than the bounded fit admits.
    TooManyPairs {
        have: usize,
        max: usize,
    },
    /// Fewer complete pairs than any fit can use.
    TooFewPairs {
        have: usize,
        need: usize,
    },
    /// The point lists differ in length.
    Unpaired {
        moving: usize,
        fixed: usize,
    },
    /// The configuration does not determine a rotation.
    Degenerate {
        /// Per world axis, whether rotation about it is undetermined.
        weak_axes: [bool; 3],
    },
    /// The two sets are in different units.
    UnitMismatch {
        /// Median fixed pair distance over median moving pair distance.
        ratio: f64,
    },
    /// The fit leaves the scans apart: a mis-click, not a registration.
    Apart {
        /// Centre-to-centre separation, in mm.
        separation: f64,
        /// Largest separation at which the bounds still overlap, in mm.
        allowed: f64,
    },
    /// A supplied point, normal, or bound is not finite.
    NonFinite,
    /// Two clicked normals disagree after their roll estimates are averaged.
    Inconsistent {
        /// Implied lateral displacement, in mm.
        error_mm: f64,
    },
}

const ALL_AXES_WEAK: FitRejection = FitRejection::Degenerate {
    weak_axes: [true, true, true],
};

/// Bounds for the overlap guard; each centre is in its own mesh's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitBounds {
    /// Bounding-box centre of the moving mesh, in its local frame.
    pub moving_center: DVec3,
    /// Bounding-box diagonal of the moving mesh, in millimetres.
    pub moving_extent: f64,
    /// Bounding-box centre of the fixed mesh, in world.
    pub fixed_center: DVec3,
    /// Bounding-box diagonal of the fixed mesh, in millimetres.
    pub fixed_extent: f64,
}

impl FitBounds {
    /// Overlap miss for `rigid`: separation and allowance, or `None` when the
    /// scans still overlap.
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

/// Fit `moving` onto `fixed` and return the pose with its diagnostics.
///
/// `normals` supplies the clicked normals for the two-pair case. Returns the
/// [`FitRejection`] explaining a refusal.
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

/// Apply the overlap guard and package the diagnostics.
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
    #[allow(clippy::cast_precision_loss)]
    let count = residuals.len().max(1) as f64;
    let sum_squares: f64 = residuals.iter().map(|value| value * value).sum();
    let max_pair_err = residuals.iter().copied().fold(0.0, f64::max);
    Ok(PairFit {
        rigid,
        pair_rms: (sum_squares / count).sqrt(),
        max_pair_err,
        rejected,
        unit_ratio,
    })
}

/// Horn's closed-form fit over the pairs named by `keep`. Collinear clicks
/// leave rotation about the line undetermined.
fn horn_fit(
    moving: &[DVec3],
    fixed: &[DVec3],
    keep: &[usize],
) -> Result<Rigid, FitRejection> {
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
    let rotation = horn_quaternion(&covariance);
    Ok(Rigid::new(
        rotation,
        fixed_centroid - rotation * moving_centroid,
    ))
}

/// Whether the kept points lie on a line, and which world axes to name if so.
fn line_degeneracy(points: &[DVec3], keep: &[usize], centroid: DVec3) -> Option<FitRejection> {
    let mut spread = DMat3::ZERO;
    let mut total = 0.0f64;
    for &index in keep {
        let offset = points[index] - centroid;
        spread += outer(offset, offset);
        total += offset.length_squared();
    }
    if total <= f64::MIN_POSITIVE {
        return Some(ALL_AXES_WEAK);
    }
    let direction = dominant_direction(&spread);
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
    #[allow(clippy::cast_precision_loss)]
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

/// Unit direction of greatest spread, by power iteration.
fn dominant_direction(spread: &DMat3) -> DVec3 {
    let diagonal = [
        spread.x_axis.x.abs(),
        spread.y_axis.y.abs(),
        spread.z_axis.z.abs(),
    ];
    let mut best = 0usize;
    for index in 1..3 {
        if diagonal[index] > diagonal[best] {
            best = index;
        }
    }
    let mut vector = [DVec3::X, DVec3::Y, DVec3::Z][best];
    for _ in 0..POWER_ITERATIONS {
        let next = *spread * vector;
        if next.length_squared() <= f64::MIN_POSITIVE {
            return vector;
        }
        vector = next.normalize();
    }
    vector
}

/// Two-pair fit: a right-handed frame per side from the segment and normal.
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
    #[allow(clippy::cast_precision_loss)]
    let count = keep.len() as f64;
    sum / count
}

/// Outer product `left ⊗ right`.
fn outer(left: DVec3, right: DVec3) -> DMat3 {
    DMat3::from_cols(left * right.x, left * right.y, left * right.z)
}

/// Residual distance per kept pair, in the order of `keep`.
fn residuals_of(rigid: &Rigid, moving: &[DVec3], fixed: &[DVec3], keep: &[usize]) -> Vec<f64> {
    keep.iter()
        .map(|&index| (rigid.apply(moving[index]) - fixed[index]).length())
        .collect()
}

/// Position within `keep` of the pair worth dropping, if any. Each pair is left
/// out in turn and the rest refitted.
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
        #[allow(clippy::cast_precision_loss)]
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

/// Median fixed pair distance over median moving pair distance.
fn distance_ratio(moving: &[DVec3], fixed: &[DVec3]) -> f64 {
    let mut moving_gaps = Vec::new();
    let mut fixed_gaps = Vec::new();
    for left in 0..moving.len() {
        for right in (left + 1)..moving.len() {
            moving_gaps.push(moving[left].distance(moving[right]));
            fixed_gaps.push(fixed[left].distance(fixed[right]));
        }
    }
    let moving_median = median(&mut moving_gaps);
    if moving_median <= f64::EPSILON {
        return 1.0;
    }
    median(&mut fixed_gaps) / moving_median
}

/// Upper median (element at `len / 2`). Zero when empty; sorts in place.
fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

#[cfg(test)]
#[path = "pairs_tests.rs"]
mod tests;
