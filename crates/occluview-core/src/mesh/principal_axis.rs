//! Principal axes of a point cloud: centroid and eigenvectors by descending variance.

use glam::Vec3;

/// Right-handed orthonormal axes by descending variance, with their centroid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrincipalFrame {
    /// Mean of the finite input points.
    pub centroid: Vec3,
    /// Unit axes in descending variance order, right-handed.
    pub axes: [Vec3; 3],
}

/// Frame of the finite positions in `points`, in millimetres.
///
/// Non-finite points are skipped. The iterator is traversed twice and must yield
/// the same sequence both times. `None` when fewer than three finite points
/// remain, when the largest eigenvalue of the scatter matrix is at most `1e-12` mm^2, or
/// when an axis comes out degenerate.
#[must_use]
pub(super) fn principal_frame(
    points: impl Iterator<Item = Vec3> + Clone,
) -> Option<PrincipalFrame> {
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

    let mut scatter = [[0.0_f64; 3]; 3];
    let mut finite_count: u64 = 0;
    for p in points {
        if !p.is_finite() {
            continue;
        }
        let d = (p - centroid).as_dvec3();
        scatter[0][0] += d.x * d.x;
        scatter[0][1] += d.x * d.y;
        scatter[0][2] += d.x * d.z;
        scatter[1][1] += d.y * d.y;
        scatter[1][2] += d.y * d.z;
        scatter[2][2] += d.z * d.z;
        finite_count += 1;
    }
    if finite_count < 3 {
        return None;
    }
    scatter[1][0] = scatter[0][1];
    scatter[2][0] = scatter[0][2];
    scatter[2][1] = scatter[1][2];

    let (eigenvalues, eigenvectors) = jacobi_eigen_symmetric_3x3(scatter)?;

    // Coincident points give a zero scatter matrix; reject it.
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
    // Re-orthogonalize against drift; the cross product keeps it right-handed.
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

const JACOBI_MAX_SWEEPS: usize = 64;

/// Sum of the three off-diagonal magnitudes at or below which a sweep stops, in mm^2.
const JACOBI_CONVERGED_OFF_DIAGONAL: f64 = 1e-12;

/// Off-diagonal magnitude at or below which the Jacobi rotation is skipped, in mm^2.
const JACOBI_NEGLIGIBLE_PAIR: f64 = 1e-15;

/// Cyclic Jacobi solver for a symmetric 3x3 matrix.
///
/// Returns the diagonal as eigenvalues and the orthonormal eigenvectors as the
/// columns of the matrix; eigenvalues are not sorted. Stops after
/// [`JACOBI_MAX_SWEEPS`] sweeps whether or not the off-diagonals reached
/// [`JACOBI_CONVERGED_OFF_DIAGONAL`]. `None` when an entry is non-finite.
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
