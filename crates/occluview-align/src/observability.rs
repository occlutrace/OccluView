//! Sensitivity of a nearest-point deviation map to rigid displacement.
//!
//! ```text
//! sensitivity(ξ) = RMS(seen) / RMS(true) = sqrt( ξᵀCξ / ξᵀMξ )
//! ```
//!
//! `C` is the point-to-plane normal matrix, `M` the full rigid-motion metric.
//! The six generalized eigenvalues describe observable motion; the smallest
//! is the least observable direction (Gelfand et al., 3DIM 2003).

use glam::DVec3;
use rayon::prelude::*;

use crate::deviation::{measured_hit_with_scratch, DeviationSettings};
use crate::sample::{sample_vertices, surface_query_control, vertex_at};
use crate::{CancelFlag, Rigid, Soup, SurfaceIndex};
use occluview_geometry::surface::SurfaceQueryScratch;

/// Vertices sampled for the estimate. Caps the correspondence work; the
/// fixed-stride sampling in `sample_vertices` spreads them over the surface.
const SAMPLE_BUDGET: usize = 40_000;

/// Fewer measured samples than this cannot determine six degrees of freedom
/// with any margin. Same floor as [`crate::MIN_MEASURED`].
const MIN_SAMPLES: usize = 32;

/// A Cholesky pivot at or below this means the sampled points do not span the
/// six rigid degrees of freedom: a single point, or a line of them.
const MIN_PIVOT: f64 = 1e-12;

/// Sensitivities at or below this are rounding noise in a blind mode, not a
/// measured response: a 1 mm displacement moves the reading by at most
/// 10 nanometres. Dimensionless: reported RMS per true RMS.
const BLIND_SENSITIVITY: f64 = 1e-5;

/// Cyclic Jacobi sweeps per 6x6 diagonalization. Fixed rather than
/// tolerance-driven, so the result cannot vary with rounding.
const SIX_BY_SIX_SWEEPS: usize = 32;

/// A symmetric six-by-six, row-major.
type Matrix6 = [[f64; 6]; 6];

/// How much of a rigid displacement this pair of surfaces converts into
/// measured distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Observability {
    /// The six rigid modes' sensitivities, smallest first, each in `[0, 1]`:
    /// millimetres of reported RMS deviation per millimetre of true RMS
    /// displacement. `1.0` is fully visible, `0.0` is invisible.
    pub sensitivity: [f64; 6],
    /// Rotation part of the least visible mode, in radians about [`Self::pivot`],
    /// scaled so the mode displaces the measured surface by 1 mm RMS.
    pub blind_rotation: DVec3,
    /// Translation part of the least visible mode, in millimetres, on the same
    /// 1 mm RMS scale.
    pub blind_translation: DVec3,
    /// Centroid of the measured points, in the fixed frame: the point
    /// [`Self::blind_rotation`] turns about.
    pub pivot: DVec3,
    /// Sampled vertices that carried a correspondence.
    pub samples: u32,
}

impl Observability {
    /// Fraction of a rigid displacement that reaches the number, in the
    /// direction this pair of surfaces is blindest in.
    #[must_use]
    pub fn worst_sensitivity(&self) -> f64 {
        self.sensitivity[0]
    }

    /// Fraction that reaches the number in the direction it sees best.
    #[must_use]
    pub fn best_sensitivity(&self) -> f64 {
        self.sensitivity[5]
    }

    /// The largest true rigid displacement, as an RMS in millimetres, that
    /// could be hiding behind a reported RMS deviation of `reported_rms_mm`.
    ///
    /// Infinite when the worst sensitivity is at or below `BLIND_SENSITIVITY`,
    /// or when `reported_rms_mm` is not finite: a free slide is unbounded.
    ///
    /// First order in the displacement: exact in the limit, a few percent low
    /// at clinical offsets. A negative `reported_rms_mm` gives a negative result.
    #[must_use]
    pub fn hidden_displacement_mm(&self, reported_rms_mm: f64) -> f64 {
        let worst = self.worst_sensitivity();
        if worst <= BLIND_SENSITIVITY || !reported_rms_mm.is_finite() {
            return f64::INFINITY;
        }
        reported_rms_mm / worst
    }

    /// Whether the worst sensitivity is below `0.1`: more than ten times the
    /// reported RMS could hide behind the number on screen.
    #[must_use]
    pub fn has_blind_direction(&self) -> bool {
        self.worst_sensitivity() < 0.1
    }
}

/// Measure what the deviation map for this pair can and cannot see.
///
/// `None` when too little of the moving mesh reaches the fixed surface, when
/// the samples do not span six degrees of freedom (a point or a line of them),
/// or when the run is cancelled. A planar patch does span them, with three
/// blind modes.
///
/// Deterministic: matrices are folded serially in sample order, so the answer
/// is bit-identical across thread counts.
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

    let (seen, metric) = accumulate(&hits, pivot);
    let lower = cholesky(&metric)?;
    let (values, vectors) = jacobi(&whiten(&lower, &seen));

    let mut order = [0usize; 6];
    for (slot, entry) in order.iter_mut().enumerate() {
        *entry = slot;
    }
    order.sort_by(|left, right| values[*left].total_cmp(&values[*right]));

    let mut sensitivity = [0.0f64; 6];
    for (slot, source) in order.iter().enumerate() {
        sensitivity[slot] = values[*source].max(0.0).sqrt().min(1.0);
    }

    // The eigenvector is unit in the whitened frame, where `ξᵀMξ = 1`, so the
    // mode it names displaces the surface by `sqrt(1/N)` mm RMS. Scaling by
    // `sqrt(N)` puts it on the 1 mm RMS scale the fields promise.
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

/// Fold the correspondences into `C` (what the map sees) and `M` (what moved).
///
/// Serial and in sample order: a parallel reduction over floating-point sums
/// gives a different last bit for a different thread count.
fn accumulate(hits: &[Option<(DVec3, DVec3)>], pivot: DVec3) -> (Matrix6, Matrix6) {
    let mut seen = [[0.0f64; 6]; 6];
    let mut metric = [[0.0f64; 6]; 6];
    for (point, normal) in hits.iter().flatten() {
        let radius = *point - pivot;
        let moment = radius.cross(*normal);
        let row = [moment.x, moment.y, moment.z, normal.x, normal.y, normal.z];
        for (index, target) in seen.iter_mut().enumerate() {
            for (slot, cell) in target.iter_mut().enumerate() {
                *cell += row[index] * row[slot];
            }
        }
        // `Gᵢ` maps a twist to a displacement: `δ = ω × r + v`, one row per
        // world axis.
        let jacobian = [
            [0.0, radius.z, -radius.y, 1.0, 0.0, 0.0],
            [-radius.z, 0.0, radius.x, 0.0, 1.0, 0.0],
            [radius.y, -radius.x, 0.0, 0.0, 0.0, 1.0],
        ];
        for axis in &jacobian {
            for (index, target) in metric.iter_mut().enumerate() {
                for (slot, cell) in target.iter_mut().enumerate() {
                    *cell += axis[index] * axis[slot];
                }
            }
        }
    }
    (seen, metric)
}

/// Lower-triangular `L` with `L Lᵀ = matrix`, or `None` when the matrix is not
/// positive definite, which here means the samples do not span six degrees of
/// freedom.
///
/// `MIN_PIVOT` and `is_finite` are the only rejection path: this factorisation
/// has no damping and no retry, so an untrusted pivot must answer `None`.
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
                // `is_finite` first, so a NaN pivot is rejected rather than
                // slipping through a comparison that is false either way.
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

/// `L⁻¹ A L⁻ᵀ`, which turns the generalized problem `Cξ = λMξ` into an
/// ordinary symmetric one: two triangular solves, by `L` down the columns,
/// then by `Lᵀ` along the rows.
#[allow(clippy::needless_range_loop)]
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

/// Carry a whitened vector back to a twist: solve `Lᵀ ξ = y`.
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

/// Cyclic Jacobi on a symmetric 6x6: eigenvalues on the diagonal, eigenvectors
/// in the columns.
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
