//! Principal axes of a point cloud: centroid and eigenvectors by descending variance.

use glam::{DVec3, Vec3};
use rayon::prelude::*;

/// Right-handed orthonormal axes by descending variance, with their centroid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrincipalFrame {
    /// Mean of the finite input points.
    pub centroid: Vec3,
    /// Unit axes in descending variance order, right-handed.
    pub axes: [Vec3; 3],
}

/// Points summed as one block; fixed, so that the sums and the frame do not depend on how many
/// threads took part.
const FRAME_BLOCK: usize = 1 << 16;

#[cfg(test)]
fn principal_frame(points: impl Iterator<Item = Vec3>) -> Option<PrincipalFrame> {
    principal_frame_of(&points.collect::<Vec<_>>(), |&point| point)
}

/// Frame of the finite positions among `items`; `None` below three or for a degenerate spread.
#[must_use]
pub(super) fn principal_frame_of<T: Sync>(
    items: &[T],
    position: impl Fn(&T) -> Vec3 + Sync,
) -> Option<PrincipalFrame> {
    let centroid = centroid_of(items, &position)?;
    let centroid_f32 = centroid.as_vec3();
    let scatter = scatter_of(items, &position, centroid);

    let (eigenvalues, eigenvectors) = jacobi_eigen_symmetric_3x3(scatter)?;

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

    #[allow(
        clippy::cast_possible_truncation,
        reason = "unit eigenvector components narrow to f32"
    )]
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
        centroid: centroid_f32,
        axes: [a0, a1, a2],
    })
}

/// Mean of the finite positions among `items`; `None` below three of them.
fn centroid_of<T: Sync>(items: &[T], position: &(impl Fn(&T) -> Vec3 + Sync)) -> Option<DVec3> {
    let sums: Vec<(DVec3, u64)> = items
        .par_chunks(FRAME_BLOCK)
        .map(|block| {
            let mut sum = DVec3::ZERO;
            let mut count = 0u64;
            for p in block.iter().map(position).filter(|p| p.is_finite()) {
                sum += p.as_dvec3();
                count += 1;
            }
            (sum, count)
        })
        .collect();
    let (centroid, count) = sums
        .into_iter()
        .fold((DVec3::ZERO, 0u64), |(sum, count), (s, c)| {
            (sum + s, count + c)
        });
    if count < 3 {
        return None;
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "point count is small relative to f32 precision"
    )]
    let centroid = centroid / count as f64;
    Some(centroid)
}

/// Scatter matrix of the finite positions among `items` about `centroid`.
fn scatter_of<T: Sync>(
    items: &[T],
    position: &(impl Fn(&T) -> Vec3 + Sync),
    centroid: DVec3,
) -> [[f64; 3]; 3] {
    let scatters: Vec<[[f64; 3]; 3]> = items
        .par_chunks(FRAME_BLOCK)
        .map(|block| {
            let mut scatter = [[0.0_f64; 3]; 3];
            for p in block.iter().map(position).filter(|p| p.is_finite()) {
                let d = p.as_dvec3() - centroid;
                scatter[0][0] += d.x * d.x;
                scatter[0][1] += d.x * d.y;
                scatter[0][2] += d.x * d.z;
                scatter[1][1] += d.y * d.y;
                scatter[1][2] += d.y * d.z;
                scatter[2][2] += d.z * d.z;
            }
            scatter
        })
        .collect();
    let mut scatter = [[0.0_f64; 3]; 3];
    for block in scatters {
        for (row, block_row) in scatter.iter_mut().zip(block) {
            for (entry, value) in row.iter_mut().zip(block_row) {
                *entry += value;
            }
        }
    }
    scatter[1][0] = scatter[0][1];
    scatter[2][0] = scatter[0][2];
    scatter[2][1] = scatter[1][2];
    scatter
}

const JACOBI_MAX_SWEEPS: usize = 64;

const JACOBI_CONVERGED_OFF_DIAGONAL: f64 = 1e-12;

const JACOBI_NEGLIGIBLE_PAIR: f64 = 1e-15;

#[allow(
    clippy::many_single_char_names,
    reason = "Jacobi loop indices follow matrix algebra"
)]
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
