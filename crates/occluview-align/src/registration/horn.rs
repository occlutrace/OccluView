//! Horn's unit quaternion from the cross-covariance of two centered point sets.
//!
//! Builds the symmetric 4x4 quaternion matrix from the cross-covariance following
//! B. K. P. Horn, "Closed-form solution of absolute orientation using unit quaternions",
//! JOSA A 4(4):629-642 (1987), then takes its dominant eigenvector by Jacobi rotations.
//! The covariance is scaled by the leading binade of its largest entry so the eigenvalue
//! problem stays well conditioned across magnitudes.

use glam::{DMat3, DQuat};

/// Maximum Jacobi sweeps over the scaled 4x4 quaternion matrix. Each sweep clears all six
/// off-diagonal entries; a 4x4 symmetric Jacobi iteration converges quadratically, so 24
/// sweeps is far beyond the count needed for double precision while bounding work.
const HORN_SWEEPS: usize = 24;

/// Stop threshold for the sum of squared off-diagonal entries on the scaled matrix. The
/// covariance is divided by the leading binade of its largest entry, so entries are O(1)
/// and `f64::EPSILON^2` marks rotated off-diagonals at roundoff noise.
const OFF_DIAGONAL_FLOOR: f64 = f64::EPSILON * f64::EPSILON;

/// Unit quaternion aligning centered moving points to fixed from their cross-covariance.
pub(crate) fn horn_quaternion(covariance: &DMat3) -> DQuat {
    let entries = covariance.to_cols_array_2d();
    let largest = entries
        .iter()
        .flatten()
        .map(|value| value.abs())
        .fold(0., f64::max);
    if !largest.is_finite() || largest <= 0. {
        return DQuat::IDENTITY;
    }
    let exponent = (largest.to_bits() >> 52) & 0x7ff;
    let scale = if exponent == 0 {
        let top = largest.to_bits().ilog2();
        f64::from_bits(1u64 << top)
    } else {
        f64::from_bits(exponent << 52)
    };
    let (sxx, sxy, sxz) = (
        entries[0][0] / scale,
        entries[1][0] / scale,
        entries[2][0] / scale,
    );
    let (syx, syy, syz) = (
        entries[0][1] / scale,
        entries[1][1] / scale,
        entries[2][1] / scale,
    );
    let (szx, szy, szz) = (
        entries[0][2] / scale,
        entries[1][2] / scale,
        entries[2][2] / scale,
    );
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
        if off_diagonal <= OFF_DIAGONAL_FLOOR {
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

    #[test]
    fn rescaling_the_covariance_keeps_its_rotation() {
        use glam::DVec3;

        let truth = DQuat::from_axis_angle(DVec3::new(0.2, 0.5, 0.7).normalize(), 1.1);
        let covariance =
            DMat3::from_diagonal(DVec3::new(1., 2., 3.)) * DMat3::from_quat(truth.conjugate());
        for scale in [1., 1.0e-300, 4.0e307] {
            let found = horn_quaternion(&(covariance * scale));
            assert!(
                found.dot(truth).abs() > 0.999_999,
                "scale {scale}: {found:?} vs {truth:?}"
            );
        }
    }
}
