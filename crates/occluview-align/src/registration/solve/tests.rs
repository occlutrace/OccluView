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
