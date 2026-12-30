//! Dense rigid and point-to-plane solves used by the search.

use glam::{DMat3, DQuat, DVec3};

use crate::Rigid;

const DAMPING: f64 = 1e-9;

const DAMPING_GROWTH: f64 = 100.;

const DAMPING_TRIES: usize = 5;

const JACOBI_SWEEPS: usize = 64;

pub(super) fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.
}

/// Weighted running mean updated in add order.
#[derive(Default)]
pub(super) struct WeightedCentroid {
    pub(super) total: f64,
    pub(super) point: DVec3,
}

impl WeightedCentroid {
    /// Add `weight` at `point`, accumulating the total before the mean shifts.
    pub(super) fn add(&mut self, weight: f64, point: DVec3) {
        self.total += weight;
        self.point += (point - self.point) * (weight / self.total);
    }
}

/// Weighted least-squares rigid motion; `None` below three positive-weight pairs, with a
/// negative or non-finite weight, or with a non-finite pose.
pub(super) fn rigid_from_pairs(
    pairs: impl Iterator<Item = (DVec3, DVec3, f64)> + Clone,
) -> Option<Rigid> {
    let (mut moving, mut fixed, mut count) = (
        WeightedCentroid::default(),
        WeightedCentroid::default(),
        0usize,
    );
    for (from, to, weight) in pairs.clone() {
        if !weight.is_finite() || weight < 0. {
            return None;
        }
        if weight == 0. {
            continue;
        }
        moving.add(weight, from);
        fixed.add(weight, to);
        count += 1;
    }
    if count < 3 || !positive(moving.total) {
        return None;
    }
    let mut covariance = DMat3::ZERO;
    for (from, to, weight) in pairs {
        let (left, right) = ((from - moving.point) * weight, to - fixed.point);
        covariance += DMat3::from_cols(left * right.x, left * right.y, left * right.z);
    }
    if covariance
        .to_cols_array()
        .iter()
        .any(|value| !value.is_finite())
    {
        return None;
    }
    let rotation = super::horn::horn_quaternion(&covariance);
    let pose = Rigid::new(rotation, fixed.point - rotation * moving.point);
    pose.is_finite().then_some(pose)
}

/// Normal equations of weighted squared plane offsets about `pivot`: rotation then shift.
#[derive(Clone, Copy)]
pub(super) struct PlaneSystem {
    pivot: DVec3,
    matrix: [[f64; 6]; 6],
    gradient: [f64; 6],
    weight: f64,
}

impl PlaneSystem {
    /// Empty system whose plane offsets are measured about `pivot`.
    pub(super) fn new(pivot: DVec3) -> Self {
        Self {
            pivot,
            matrix: [[0.; 6]; 6],
            gradient: [0.; 6],
            weight: 0.,
        }
    }

    /// Add the weighted plane term of `point` with signed `offset` along unit `normal`.
    pub(super) fn add(&mut self, point: DVec3, normal: DVec3, offset: f64, weight: f64) {
        let torque = (point - self.pivot).cross(normal);
        let row = [torque.x, torque.y, torque.z, normal.x, normal.y, normal.z];
        for (i, line) in self.matrix.iter_mut().enumerate() {
            self.gradient[i] -= weight * row[i] * offset;
            for (k, value) in line.iter_mut().enumerate() {
                *value += weight * row[i] * row[k];
            }
        }
        self.weight += weight;
    }

    /// Step from the damped normal equations; `None` with non-positive total weight or when
    /// every damping load fails.
    pub(super) fn step(&self) -> Option<Rigid> {
        if !positive(self.weight) {
            return None;
        }
        let mut damping = DAMPING;
        for _ in 0..DAMPING_TRIES {
            let mut damped = self.matrix;
            for (index, row) in damped.iter_mut().enumerate() {
                row[index] += damping * row[index].max(self.weight * 1e-12);
            }
            if let Some(found) = solve_symmetric(&damped, &self.gradient) {
                let rotation = DQuat::from_scaled_axis(DVec3::new(found[0], found[1], found[2]));
                let shift = DVec3::new(found[3], found[4], found[5]);
                let pose = Rigid::new(rotation, self.pivot - rotation * self.pivot + shift);
                if pose.is_finite() {
                    return Some(pose);
                }
            }
            damping *= DAMPING_GROWTH;
        }
        None
    }
}

/// Cholesky solution of `matrix * x = right`; only the lower triangle is read. `None` on a
/// bad pivot or non-finite result.
pub(super) fn solve_symmetric<const N: usize>(
    matrix: &[[f64; N]; N],
    right: &[f64; N],
) -> Option<[f64; N]> {
    let mut lower = [[0f64; N]; N];
    for row in 0..N {
        for column in 0..=row {
            let below: f64 = lower[row][..column]
                .iter()
                .zip(&lower[column][..column])
                .map(|(a, b)| a * b)
                .sum();
            let sum = matrix[row][column] - below;
            if row == column {
                if !positive(sum - f64::MIN_POSITIVE) {
                    return None;
                }
                lower[row][row] = sum.sqrt();
            } else {
                lower[row][column] = sum / lower[column][column];
            }
        }
    }
    let mut forward = [0f64; N];
    for row in 0..N {
        let mut sum = right[row];
        for inner in 0..row {
            sum -= lower[row][inner] * forward[inner];
        }
        forward[row] = sum / lower[row][row];
    }
    let mut out = [0f64; N];
    for row in (0..N).rev() {
        let mut sum = forward[row];
        for inner in row + 1..N {
            sum -= lower[inner][row] * out[inner];
        }
        out[row] = sum / lower[row][row];
    }
    out.iter().all(|value| value.is_finite()).then_some(out)
}

/// Eigenvalues in rising order and their unit vectors; `matrix` must be finite and symmetric.
pub(super) fn eigen<const N: usize>(mut matrix: [[f64; N]; N]) -> ([f64; N], [[f64; N]; N]) {
    let mut vectors = [[0f64; N]; N];
    for (index, row) in vectors.iter_mut().enumerate() {
        row[index] = 1.;
    }
    let scale = matrix
        .iter()
        .flatten()
        .map(|value| value.abs())
        .fold(0., f64::max);
    if scale == 0. {
        let mut order: [usize; N] = std::array::from_fn(|i| i);
        order.sort_by(|&a, &b| matrix[a][a].total_cmp(&matrix[b][b]).then(a.cmp(&b)));
        return (
            order.map(|i| matrix[i][i]),
            order.map(|i| std::array::from_fn(|row| vectors[row][i])),
        );
    }
    for row in &mut matrix {
        for value in row {
            *value /= scale;
        }
    }
    for _ in 0..JACOBI_SWEEPS {
        let mut off = 0f64;
        for p in 0..N {
            for q in p + 1..N {
                off = off.max(matrix[p][q].abs());
                if matrix[p][q] == 0. {
                    continue;
                }
                let theta = (matrix[q][q] - matrix[p][p]) / (2. * matrix[p][q]);
                let tangent = theta.signum() / (theta.abs() + (1. + theta * theta).sqrt());
                let cosine = 1. / (1. + tangent * tangent).sqrt();
                let sine = tangent * cosine;
                for row in &mut matrix {
                    let (a, b) = (row[p], row[q]);
                    row[p] = cosine * a - sine * b;
                    row[q] = sine * a + cosine * b;
                }
                let (top, bottom) = (matrix[p], matrix[q]);
                for k in 0..N {
                    matrix[p][k] = cosine * top[k] - sine * bottom[k];
                    matrix[q][k] = sine * top[k] + cosine * bottom[k];
                }
                for row in &mut vectors {
                    let (a, b) = (row[p], row[q]);
                    row[p] = cosine * a - sine * b;
                    row[q] = sine * a + cosine * b;
                }
            }
        }
        if off <= 1e-15 {
            break;
        }
    }
    let mut order: [usize; N] = std::array::from_fn(|i| i);
    order.sort_by(|&a, &b| matrix[a][a].total_cmp(&matrix[b][b]).then(a.cmp(&b)));
    (
        order.map(|i| matrix[i][i] * scale),
        order.map(|i| std::array::from_fn(|row| vectors[row][i])),
    )
}

#[cfg(test)]
mod tests;
