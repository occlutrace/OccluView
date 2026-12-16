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

/// Weighted least-squares rigid motion; `None` below three positive-weight pairs, with a
/// negative or non-finite weight, or with a non-finite pose.
pub(super) fn rigid_from_pairs(
    pairs: impl Iterator<Item = (DVec3, DVec3, f64)> + Clone,
) -> Option<Rigid> {
    let (mut moving, mut fixed, mut total, mut count) = (DVec3::ZERO, DVec3::ZERO, 0., 0usize);
    for (from, to, weight) in pairs.clone() {
        if !weight.is_finite() || weight < 0. {
            return None;
        }
        if weight == 0. {
            continue;
        }
        total += weight;
        let share = if total == 0. { 0. } else { weight / total };
        moving += (from - moving) * share;
        fixed += (to - fixed) * share;
        count += 1;
    }
    if count < 3 || !positive(total) {
        return None;
    }
    let mut covariance = DMat3::ZERO;
    for (from, to, weight) in pairs {
        let (left, right) = ((from - moving) * weight, to - fixed);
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
    let pose = Rigid::new(rotation, fixed - rotation * moving);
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
mod tests {
    use super::*;

    fn points() -> Vec<DVec3> {
        (0..40)
            .map(|i| {
                let t = f64::from(i);
                DVec3::new(
                    (t * 0.7).sin() * 9.,
                    (t * 1.3).cos() * 6.,
                    (t * 0.37).sin() * 4.,
                )
            })
            .collect()
    }

    #[test]
    fn a_rigid_fit_recovers_the_motion_of_exact_pairs() {
        let truth = Rigid::new(
            DQuat::from_axis_angle(DVec3::new(0.2, 0.9, -0.4).normalize(), 2.1),
            DVec3::new(12., -3., 7.),
        );
        let moving = points();
        let pairs = moving.iter().map(|&p| (p, truth.apply(p), 1.));
        let found = rigid_from_pairs(pairs).unwrap();
        for &p in &moving {
            assert!(found.apply(p).distance(truth.apply(p)) < 1e-9);
        }
        assert!(rigid_from_pairs(moving.iter().take(2).map(|&p| (p, p, 1.))).is_none());
    }

    #[test]
    fn a_leading_zero_weight_pair_is_ignored_by_the_fit() {
        let truth = Rigid::new(
            DQuat::from_axis_angle(DVec3::new(0.2, 0.9, -0.4).normalize(), 2.1),
            DVec3::new(12., -3., 7.),
        );
        let moving = points();
        let pairs: Vec<_> = moving
            .iter()
            .take(4)
            .enumerate()
            .map(|(index, &p)| (p, truth.apply(p), if index == 0 { 0. } else { 1. }))
            .collect();
        let found = rigid_from_pairs(pairs.into_iter()).unwrap();
        for &p in &moving[1..4] {
            assert!(found.apply(p).distance(truth.apply(p)) < 1e-9);
        }
    }

    #[test]
    fn a_plane_step_removes_a_small_motion() {
        let surface: Vec<(DVec3, DVec3)> = points()
            .into_iter()
            .map(|p| (p, (p + DVec3::new(0., 0., 20.)).normalize()))
            .collect();
        let moved = Rigid::new(
            DQuat::from_axis_angle(DVec3::new(0.5, 0.2, 0.8).normalize(), 0.002),
            DVec3::new(0.01, -0.02, 0.015),
        );
        let mut system = PlaneSystem::new(DVec3::new(1., 2., 3.));
        for (point, normal) in &surface {
            let at = moved.apply(*point);
            system.add(at, *normal, (at - *point).dot(*normal), 1.);
        }
        let step = system.step().unwrap();
        for (point, normal) in &surface {
            let back = step.apply(moved.apply(*point));
            assert!((back - *point).dot(*normal).abs() < 1e-5);
        }
    }

    #[test]
    fn a_non_positive_definite_system_has_no_solution() {
        let matrix = [[1.0, 2.0], [2.0, 1.0]];
        assert!(
            solve_symmetric(&matrix, &[1.0, 1.0]).is_none(),
            "an indefinite matrix has no Cholesky solution"
        );
    }

    #[test]
    fn solve_symmetric_reads_only_the_lower_triangle() {
        let matrix = [[2.0, f64::NAN], [1.0, 2.0]];
        let solution = solve_symmetric(&matrix, &[3.0, 3.0]).unwrap();
        assert!((solution[0] - 1.0).abs() < 1e-12);
        assert!((solution[1] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn eigenvalues_rise_and_rebuild_the_matrix() {
        let mut matrix = [[0f64; 6]; 6];
        for (i, row) in matrix.iter_mut().enumerate() {
            for (k, value) in row.iter_mut().enumerate() {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "test matrix indices are small integers"
                )]
                let (a, b) = (i as f64, k as f64);
                *value = 1. / (1. + a + b) + if i == k { a } else { 0. };
            }
        }
        let (values, vectors) = eigen(matrix);
        assert!(values.windows(2).all(|pair| pair[0] <= pair[1]));
        for i in 0..6 {
            for k in 0..6 {
                let rebuilt: f64 = (0..6)
                    .map(|mode| values[mode] * vectors[mode][i] * vectors[mode][k])
                    .sum();
                assert!((rebuilt - matrix[i][k]).abs() < 1e-9, "{i} {k}");
            }
        }
    }

    #[test]
    fn a_non_finite_pair_gives_no_pose() {
        let moving = points();
        for bad in [f64::NAN, f64::INFINITY] {
            let pairs = moving
                .iter()
                .take(4)
                .map(|&point| (point, DVec3::new(bad, 0., 0.), 1.));
            assert!(rigid_from_pairs(pairs).is_none(), "bad {bad}");
        }
    }

    #[test]
    fn overflowing_covariance_gives_no_pose() {
        let moving = points();
        let pairs = moving
            .iter()
            .take(4)
            .map(|&point| (point * 1e200, point * 1e200, 1.));
        assert!(rigid_from_pairs(pairs).is_none());
    }

    #[test]
    fn zero_total_weight_gives_no_pose() {
        let moving = points();
        let pairs = moving.iter().take(4).map(|&point| (point, point, 0.));
        assert!(rigid_from_pairs(pairs).is_none());
    }

    #[test]
    fn zero_or_negative_weight_pairs_do_not_count_toward_the_minimum() {
        let moving = points();
        let truth = Rigid::new(
            DQuat::from_axis_angle(DVec3::new(0.2, 0.9, -0.4).normalize(), 2.1),
            DVec3::new(12., -3., 7.),
        );
        let pairs: Vec<_> = moving
            .iter()
            .take(3)
            .enumerate()
            .map(|(index, &point)| (point, truth.apply(point), if index < 2 { 1. } else { 0. }))
            .collect();
        assert!(rigid_from_pairs(pairs.into_iter()).is_none());
        let negative = moving
            .iter()
            .take(4)
            .map(|&point| (point, point, if point.x > 0. { -1. } else { 1. }));
        assert!(rigid_from_pairs(negative).is_none());
        let non_finite = moving.iter().take(4).map(|&point| (point, point, f64::NAN));
        assert!(rigid_from_pairs(non_finite).is_none());
    }

    #[test]
    fn an_overflowing_plane_step_gives_no_pose() {
        let mut system = PlaneSystem::new(DVec3::ZERO);
        system.add(DVec3::X, DVec3::Y, 1.0e308, 1.);
        assert!(system.step().is_none());
    }

    #[test]
    fn eigen_is_stable_when_the_matrix_is_rescaled() {
        let base = [
            [4., 1., 0., 0., 0., 0.],
            [1., 3., 0.5, 0., 0., 0.],
            [0., 0.5, 2., 0.25, 0., 0.],
            [0., 0., 0.25, 1.5, 0.2, 0.],
            [0., 0., 0., 0.2, 1., 0.1],
            [0., 0., 0., 0., 0.1, 0.5],
        ];
        for scale in [1.0e-20, 1.0e200] {
            let matrix = base.map(|row| row.map(|value| value * scale));
            let (values, vectors) = eigen(matrix);
            assert!(values.windows(2).all(|pair| pair[0] <= pair[1]));
            for i in 0..6 {
                for k in 0..6 {
                    let rebuilt: f64 = (0..6)
                        .map(|mode| values[mode] * vectors[mode][i] * vectors[mode][k])
                        .sum();
                    assert!(
                        (rebuilt - matrix[i][k]).abs() <= scale * 1e-8,
                        "scale {scale}: {i} {k} rebuilt {rebuilt} vs {}",
                        matrix[i][k]
                    );
                }
            }
        }
    }

    #[test]
    fn positive_rejects_positive_infinity() {
        assert!(!positive(f64::INFINITY));
        assert!(positive(1.));
        assert!(!positive(f64::NAN));
    }

    #[test]
    fn an_empty_plane_system_has_no_step() {
        assert!(PlaneSystem::new(DVec3::ZERO).step().is_none());
    }
}
