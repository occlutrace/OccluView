//! Sensitivity of a nearest-point deviation map to rigid displacement.
//!
//! For a rigid twist `ξ = (ω, v)` about the centroid of the measured moving
//! points, `M` is the metric of the full displacement over the sampled points
//! and `C` the metric of its component along the fixed surface normal. The
//! sensitivity of a mode is `sqrt(ξᵀCξ / ξᵀMξ)`, the fraction of an RMS
//! displacement the map reports, to first order in the displacement.
//!
//! A fixed sample budget caps the number of sampled unmasked moving vertices.
//! The estimate is `None` below `MIN_SAMPLES` measured hits, when the motion
//! metric is singular, or when the run is cancelled.

use glam::DVec3;
use rayon::prelude::*;

use occluview_geometry::surface::SurfaceQueryScratch;

use crate::deviation::{measured_hit_with_scratch, DeviationSettings};
use crate::sample::{sample_vertices, surface_query_control, vertex_at};
use crate::{CancelFlag, Rigid, Soup, SurfaceIndex};

/// Most moving vertices sampled for one estimate.
const SAMPLE_BUDGET: usize = 40_000;

/// Fewest measured samples that yield a sensitivity.
const MIN_SAMPLES: usize = 32;

/// Cholesky pivot at or below this value counts as singular.
const MIN_PIVOT: f64 = 1e-12;

/// Worst-mode sensitivity at or below which the hidden displacement is infinite.
const NEGLIGIBLE_SENSITIVITY: f64 = 1e-5;

/// Fixed Jacobi sweep count, so the result does not depend on a convergence test.
const SIX_BY_SIX_SWEEPS: usize = 32;

type Matrix6 = [[f64; 6]; 6];

/// How much of a rigid displacement this pair of surfaces converts into measured distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Observability {
    /// Six rigid modes' sensitivities, smallest first: reported RMS deviation per
    /// unit true RMS displacement, clipped into `0.0..=1.0`.
    pub sensitivity: [f64; 6],
    /// Rotation part of the least visible mode, in radians about [`Self::pivot`];
    /// the pair is scaled so the mode's RMS displacement over the sampled points
    /// is 1 mm. The shared sign of the pair is arbitrary.
    pub blind_rotation: DVec3,
    /// Translation part of the least visible mode, in millimeters; scaled as
    /// [`Self::blind_rotation`].
    pub blind_translation: DVec3,
    /// Centroid of the sampled moving points with a measured deviation, in world
    /// millimeters.
    pub pivot: DVec3,
    /// Sampled vertices with a measured deviation.
    pub samples: u32,
}

impl Observability {
    /// Smallest of the six rigid-mode sensitivities.
    #[must_use]
    pub fn worst_sensitivity(&self) -> f64 {
        self.sensitivity[0]
    }

    /// Largest of the six rigid-mode sensitivities.
    #[must_use]
    pub fn best_sensitivity(&self) -> f64 {
        self.sensitivity[5]
    }

    /// Upper bound on the true RMS displacement, in millimeters, that could have
    /// produced `reported_rms_mm`; infinite when the least visible mode reports
    /// negligible sensitivity or `reported_rms_mm` is not finite. The bound is first
    /// order in the displacement.
    #[must_use]
    pub fn hidden_displacement_mm(&self, reported_rms_mm: f64) -> f64 {
        let worst = self.worst_sensitivity();
        if worst <= NEGLIGIBLE_SENSITIVITY || !reported_rms_mm.is_finite() {
            return f64::INFINITY;
        }
        reported_rms_mm / worst
    }

    /// True when the least visible mode reports under a tenth of a true displacement.
    #[must_use]
    pub fn has_blind_direction(&self) -> bool {
        self.worst_sensitivity() < 0.1
    }
}

/// Measure what the deviation map for this pair can and cannot see. `None` when
/// too few sampled vertices produce a measured hit, when they do not span six
/// modes, or when the run is cancelled.
#[must_use]
pub fn observability(
    moving: Soup<'_>,
    fixed: &SurfaceIndex,
    pose: Rigid,
    settings: &DeviationSettings,
    cancel: &CancelFlag,
) -> Option<Observability> {
    let samples = sample_vertices(moving, SAMPLE_BUDGET);
    if samples.is_empty() || cancel.is_cancelled() {
        return None;
    }

    let query_control = surface_query_control(cancel);
    let hits: Vec<Option<(DVec3, DVec3)>> = samples
        .par_iter()
        .map_init(
            || SurfaceQueryScratch::new(&query_control).ok(),
            |scratch, &raw| {
                if cancel.is_cancelled() {
                    return None;
                }
                let local = vertex_at(moving.positions, raw as usize)?;
                let point = pose.apply(local);
                let hit = measured_hit_with_scratch(
                    fixed,
                    point,
                    settings.influence_radius_mm,
                    scratch.as_mut(),
                )
                .ok()?;
                Some((point, hit.normal.normalize()))
            },
        )
        .collect();

    if cancel.is_cancelled() {
        return None;
    }

    let mut pivot = DVec3::ZERO;
    let mut count = 0usize;
    for (point, _) in hits.iter().flatten() {
        pivot += *point;
        count += 1;
    }
    if count < MIN_SAMPLES {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let total = count as f64;
    pivot /= total;

    let (normal_metric, motion_metric) = accumulate(&hits, pivot);
    let lower = cholesky(&motion_metric)?;
    let (values, vectors) = jacobi(&whiten(&lower, &normal_metric));

    let mut order = [0usize; 6];
    for (slot, entry) in order.iter_mut().enumerate() {
        *entry = slot;
    }
    order.sort_by(|left, right| values[*left].total_cmp(&values[*right]));

    let mut sensitivity = [0.0f64; 6];
    for (slot, source) in order.iter().enumerate() {
        sensitivity[slot] = values[*source].max(0.0).sqrt().min(1.0);
    }

    let whitened: [f64; 6] = core::array::from_fn(|row| vectors[row][order[0]]);
    let twist = unwhiten(&lower, &whitened);
    let scale = total.sqrt();

    Some(Observability {
        sensitivity,
        blind_rotation: DVec3::new(twist[0], twist[1], twist[2]) * scale,
        blind_translation: DVec3::new(twist[3], twist[4], twist[5]) * scale,
        pivot,
        samples: u32::try_from(count).unwrap_or(u32::MAX),
    })
}

/// Build the normal metric `C` and the motion metric `M` about `pivot`.
fn accumulate(hits: &[Option<(DVec3, DVec3)>], pivot: DVec3) -> (Matrix6, Matrix6) {
    let mut normal_metric = [[0.0f64; 6]; 6];
    let mut motion_metric = [[0.0f64; 6]; 6];
    for (point, normal) in hits.iter().flatten() {
        let radius = *point - pivot;
        let moment = radius.cross(*normal);
        let row = [moment.x, moment.y, moment.z, normal.x, normal.y, normal.z];
        for (index, target) in normal_metric.iter_mut().enumerate() {
            for (slot, cell) in target.iter_mut().enumerate() {
                *cell += row[index] * row[slot];
            }
        }
        let jacobian = [
            [0.0, radius.z, -radius.y, 1.0, 0.0, 0.0],
            [-radius.z, 0.0, radius.x, 0.0, 1.0, 0.0],
            [radius.y, -radius.x, 0.0, 0.0, 0.0, 1.0],
        ];
        for axis in &jacobian {
            for (index, target) in motion_metric.iter_mut().enumerate() {
                for (slot, cell) in target.iter_mut().enumerate() {
                    *cell += axis[index] * axis[slot];
                }
            }
        }
    }
    (normal_metric, motion_metric)
}

/// Lower-triangular `L` with `L Lᵀ = matrix`, or `None` when not positive definite.
fn cholesky(matrix: &Matrix6) -> Option<Matrix6> {
    let mut lower = [[0.0f64; 6]; 6];
    for row in 0..6 {
        for col in 0..=row {
            let mut sum = matrix[row][col];
            #[expect(
                clippy::needless_range_loop,
                reason = "fixed 6x6 Cholesky indices preserve bit-repeatability"
            )]
            for back in 0..col {
                sum -= lower[row][back] * lower[col][back];
            }
            if row == col {
                if !sum.is_finite() || sum <= MIN_PIVOT {
                    return None;
                }
                lower[row][col] = sum.sqrt();
            } else {
                lower[row][col] = sum / lower[col][col];
            }
        }
    }
    Some(lower)
}

/// Form `L⁻¹ C L⁻ᵀ` for the Cholesky factor `lower` of the motion metric.
#[expect(
    clippy::needless_range_loop,
    reason = "fixed 6x6 triangular solve indices preserve bit-repeatability"
)]
fn whiten(lower: &Matrix6, matrix: &Matrix6) -> Matrix6 {
    let mut work = *matrix;
    for col in 0..6 {
        for row in 0..6 {
            let mut sum = work[row][col];
            for back in 0..row {
                sum -= lower[row][back] * work[back][col];
            }
            work[row][col] = sum / lower[row][row];
        }
    }
    for row in 0..6 {
        for col in 0..6 {
            let mut sum = work[row][col];
            for back in 0..col {
                sum -= lower[col][back] * work[row][back];
            }
            work[row][col] = sum / lower[col][col];
        }
    }
    work
}

/// Map a whitened eigenvector back to a twist by solving `Lᵀ w = z`.
fn unwhiten(lower: &Matrix6, whitened: &[f64; 6]) -> [f64; 6] {
    let mut out = *whitened;
    for row in (0..6).rev() {
        let mut sum = out[row];
        for forward in (row + 1)..6 {
            sum -= lower[forward][row] * out[forward];
        }
        out[row] = sum / lower[row][row];
    }
    out
}

/// Diagonalize a symmetric matrix with fixed-count Jacobi rotations; returns the
/// diagonal and the accumulated rotations.
fn jacobi(matrix: &Matrix6) -> ([f64; 6], Matrix6) {
    let mut work = *matrix;
    let mut vectors = [[0.0f64; 6]; 6];
    for (slot, row) in vectors.iter_mut().enumerate() {
        row[slot] = 1.0;
    }
    for _ in 0..SIX_BY_SIX_SWEEPS {
        for p in 0..5 {
            for q in (p + 1)..6 {
                let off = work[p][q];
                if off == 0.0 {
                    continue;
                }
                let theta = (work[q][q] - work[p][p]) / (2.0 * off);
                let sign = if theta >= 0.0 { 1.0 } else { -1.0 };
                let tangent = sign / (theta.abs() + theta.mul_add(theta, 1.0).sqrt());
                let cosine = 1.0 / tangent.mul_add(tangent, 1.0).sqrt();
                let sine = tangent * cosine;
                for row in &mut work {
                    let (left, right) = (row[p], row[q]);
                    row[p] = cosine * left - sine * right;
                    row[q] = sine * left + cosine * right;
                }
                #[expect(
                    clippy::needless_range_loop,
                    reason = "fixed 6x6 Jacobi indices preserve bit-repeatability"
                )]
                for slot in 0..6 {
                    let (left, right) = (work[p][slot], work[q][slot]);
                    work[p][slot] = cosine * left - sine * right;
                    work[q][slot] = sine * left + cosine * right;
                }
                for row in &mut vectors {
                    let (left, right) = (row[p], row[q]);
                    row[p] = cosine * left - sine * right;
                    row[q] = sine * left + cosine * right;
                }
            }
        }
    }
    (core::array::from_fn(|slot| work[slot][slot]), vectors)
}

#[cfg(test)]
#[path = "observability_tests.rs"]
mod tests;
