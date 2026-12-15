//! Horn's unit quaternion from the cross-covariance of two centered point sets.

use glam::{DMat3, DQuat};

/// Maximum Jacobi rotation sweeps for the dominant eigenvector.
const HORN_SWEEPS: usize = 24;

/// Least-squares rotation carrying the moving points onto the fixed ones, as a unit quaternion;
/// `covariance` sums each centroid-centered moving offset's outer product with its fixed offset (moving rows, fixed columns); zero covariance yields identity.
#[expect(
    clippy::similar_names,
    reason = "matrix entry names follow the sxx, syy, szz convention"
)]
pub(crate) fn horn_quaternion(covariance: &DMat3) -> DQuat {
    let entries = covariance.to_cols_array_2d();
    let (sxx, sxy, sxz) = (entries[0][0], entries[1][0], entries[2][0]);
    let (syx, syy, syz) = (entries[0][1], entries[1][1], entries[2][1]);
    let (szx, szy, szz) = (entries[0][2], entries[1][2], entries[2][2]);
    let matrix = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let [real, i, j, k] = dominant_eigenvector(matrix);
    let quaternion = DQuat::from_xyzw(i, j, k, real);
    if quaternion.length_squared() > 0.0 {
        quaternion.normalize()
    } else {
        DQuat::IDENTITY
    }
}

/// Eigenvector of the largest diagonal entry after at most `HORN_SWEEPS` Jacobi sweeps, in
/// [real, i, j, k] order; sweeps stop when the sum of squared entries above the diagonal is at most `f64::EPSILON`.
#[expect(
    clippy::needless_range_loop,
    reason = "Jacobi sweeps index rows and columns by position"
)]
fn dominant_eigenvector(mut matrix: [[f64; 4]; 4]) -> [f64; 4] {
    let mut basis = [[0.0f64; 4]; 4];
    for (index, row) in basis.iter_mut().enumerate() {
        row[index] = 1.0;
    }
    for _ in 0..HORN_SWEEPS {
        let mut off_diagonal = 0.0;
        for row in 0..4 {
            for column in (row + 1)..4 {
                off_diagonal += matrix[row][column] * matrix[row][column];
            }
        }
        if off_diagonal <= f64::EPSILON {
            break;
        }
        for row in 0..4 {
            for column in (row + 1)..4 {
                if matrix[row][column].abs() <= f64::MIN_POSITIVE {
                    continue;
                }
                let theta =
                    (matrix[column][column] - matrix[row][row]) / (2.0 * matrix[row][column]);
                let sign = if theta >= 0.0 { 1.0 } else { -1.0 };
                let tangent = sign / (theta.abs() + theta.mul_add(theta, 1.0).sqrt());
                let cosine = 1.0 / tangent.mul_add(tangent, 1.0).sqrt();
                let sine = tangent * cosine;
                rotate_columns(&mut matrix, row, column, cosine, sine);
                for index in 0..4 {
                    let left = matrix[row][index];
                    let right = matrix[column][index];
                    matrix[row][index] = cosine * left - sine * right;
                    matrix[column][index] = sine * left + cosine * right;
                }
                rotate_columns(&mut basis, row, column, cosine, sine);
            }
        }
    }
    let mut best = 0usize;
    for index in 1..4 {
        if matrix[index][index] > matrix[best][best] {
            best = index;
        }
    }
    [
        basis[0][best],
        basis[1][best],
        basis[2][best],
        basis[3][best],
    ]
}

fn rotate_columns(matrix: &mut [[f64; 4]; 4], left: usize, right: usize, cosine: f64, sine: f64) {
    for row in matrix {
        let first = row[left];
        let second = row[right];
        row[left] = cosine * first - sine * second;
        row[right] = sine * first + cosine * second;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_covariance_yields_the_identity_rotation() {
        assert_eq!(horn_quaternion(&DMat3::ZERO), DQuat::IDENTITY);
    }
}
