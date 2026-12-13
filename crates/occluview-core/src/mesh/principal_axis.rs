//! Principal axes (PCA) of a point cloud: the eigenvectors of the covariance
//! matrix of vertex positions, sorted by descending variance, plus the
//! centroid they were computed about.
//!
//! The per-mesh frame anchors cut orientation to global shape rather than the
//! hit triangle normal; the projected centroid-to-surface direction varies
//! smoothly across an arch.

use glam::Vec3;

/// A point cloud's PCA centroid and its three orthonormal axes, sorted by
/// descending variance: `axes[0]` is the direction of greatest spread,
/// `axes[2]` the least. Right-handed (`axes[2] == axes[0].cross(axes[1])`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrincipalFrame {
    /// Mean position of the points the frame was computed from.
    pub centroid: Vec3,
    /// `[greatest, middle, least]`-variance orthonormal axes.
    pub axes: [Vec3; 3],
}

/// The [`PrincipalFrame`] of `points`.
///
/// `None` when fewer than 3 finite points are present, when the spread is
/// degenerate (all points coincident, or every covariance eigenvalue below the
/// numerical floor), or when an axis cannot be normalized.
#[must_use]
pub fn principal_frame(points: impl Iterator<Item = Vec3> + Clone) -> Option<PrincipalFrame> {
    let mut count: u64 = 0;
    let mut centroid = Vec3::ZERO;
    for p in points.clone() {
        if !p.is_finite() {
            continue;
        }
        centroid += p;
        count += 1;
    }
    if count < 3 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let centroid = centroid / count as f32;

    // Covariance matrix in f64 (symmetric; only the upper triangle is
    // accumulated). The corner differences are still f32, so this limits
    // rounding in the accumulation, not in `p - centroid`.
    let mut cov = [[0.0_f64; 3]; 3];
    let mut finite_count: u64 = 0;
    for p in points {
        if !p.is_finite() {
            continue;
        }
        let d = (p - centroid).as_dvec3();
        cov[0][0] += d.x * d.x;
        cov[0][1] += d.x * d.y;
        cov[0][2] += d.x * d.z;
        cov[1][1] += d.y * d.y;
        cov[1][2] += d.y * d.z;
        cov[2][2] += d.z * d.z;
        finite_count += 1;
    }
    if finite_count < 3 {
        return None;
    }
    cov[1][0] = cov[0][1];
    cov[2][0] = cov[0][2];
    cov[2][1] = cov[1][2];

    let (eigenvalues, eigenvectors) = jacobi_eigen_symmetric_3x3(cov)?;

    // Every point coincident: the covariance matrix is all zeros, so Jacobi
    // hands back the identity basis with zero eigenvalues, unrelated to any
    // spread in the data. Return None instead of an arbitrary basis.
    let largest_eigenvalue = eigenvalues.iter().copied().fold(0.0_f64, f64::max);
    if largest_eigenvalue <= 1e-12 {
        return None;
    }

    let mut order = [0usize, 1, 2];
    order.sort_by(|&a, &b| {
        eigenvalues[b]
            .partial_cmp(&eigenvalues[a])
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // f64 -> f32: eigenvector components of a normalized-ish direction, well
    // within f32 range; only precision (not magnitude) is lost.
    #[allow(clippy::cast_possible_truncation)]
    let eigenvector_column = |i: usize| -> Vec3 {
        Vec3::new(
            eigenvectors[0][i] as f32,
            eigenvectors[1][i] as f32,
            eigenvectors[2][i] as f32,
        )
    };
    let a0 = eigenvector_column(order[0]).normalize_or_zero();
    let a1_raw = eigenvector_column(order[1]).normalize_or_zero();
    if a0.length_squared() <= f32::EPSILON || a1_raw.length_squared() <= f32::EPSILON {
        return None;
    }
    // Jacobi already gives orthogonal eigenvectors for a symmetric matrix;
    // re-orthogonalize defensively against floating-point drift and derive
    // the third axis via cross product for an exactly orthonormal,
    // guaranteed-right-handed frame (never a reflection).
    let a1 = (a1_raw - a0 * a0.dot(a1_raw)).normalize_or_zero();
    if a1.length_squared() <= f32::EPSILON {
        return None;
    }
    let a2 = a0.cross(a1).normalize_or_zero();
    if a2.length_squared() <= f32::EPSILON {
        return None;
    }
    Some(PrincipalFrame {
        centroid,
        axes: [a0, a1, a2],
    })
}

/// Hard sweep bound for [`jacobi_eigen_symmetric_3x3`]; a safety valve, since
/// the off-diagonal tolerance converges first in practice.
const JACOBI_MAX_SWEEPS: usize = 64;
/// [`jacobi_eigen_symmetric_3x3`] convergence: stop once the sum of
/// off-diagonal magnitudes is negligible, in mm^2 like the covariance entries.
const JACOBI_CONVERGED_OFF_DIAGONAL: f64 = 1e-12;
/// [`jacobi_eigen_symmetric_3x3`]: skip a rotation for an already-negligible
/// pair, avoiding a division by a near-zero pivot. Units: mm^2.
const JACOBI_NEGLIGIBLE_PAIR: f64 = 1e-15;

/// Cyclic Jacobi eigenvalue algorithm for a symmetric 3x3 matrix (Golub & Van
/// Loan's classical rotation method): every sweep rotates the fixed pairs
/// (0,1), (0,2), (1,2) until the off-diagonal sum is below tolerance. Returns
/// `(eigenvalues, eigenvectors)` where `eigenvectors[row][col]` is the `col`-th
/// eigenvector's `row`-th component. `None` if any input entry is non-finite.
#[allow(clippy::many_single_char_names)]
fn jacobi_eigen_symmetric_3x3(mut a: [[f64; 3]; 3]) -> Option<([f64; 3], [[f64; 3]; 3])> {
    for row in &a {
        for &entry in row {
            if !entry.is_finite() {
                return None;
            }
        }
    }
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    for _ in 0..JACOBI_MAX_SWEEPS {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off <= JACOBI_CONVERGED_OFF_DIAGONAL {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q].abs() <= JACOBI_NEGLIGIBLE_PAIR {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = if theta == 0.0 {
                1.0
            } else {
                theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt())
            };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            let diag_p = a[p][p];
            let diag_q = a[q][q];
            let off_diag = a[p][q];
            a[p][p] = diag_p - t * off_diag;
            a[q][q] = diag_q + t * off_diag;
            a[p][q] = 0.0;
            a[q][p] = 0.0;
            #[expect(
                clippy::needless_range_loop,
                reason = "fixed 3x3 Jacobi indices preserve bit-repeatability"
            )]
            for i in 0..3 {
                if i != p && i != q {
                    let row_p = a[i][p];
                    let row_q = a[i][q];
                    a[i][p] = c * row_p - s * row_q;
                    a[p][i] = a[i][p];
                    a[i][q] = s * row_p + c * row_q;
                    a[q][i] = a[i][q];
                }
            }
            for row in &mut v {
                let col_p = row[p];
                let col_q = row[q];
                row[p] = c * col_p - s * col_q;
                row[q] = s * col_p + c * col_q;
            }
        }
    }
    Some(([a[0][0], a[1][1], a[2][2]], v))
}

#[cfg(test)]
mod tests;
