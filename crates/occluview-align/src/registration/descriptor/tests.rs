#![allow(
    clippy::cast_precision_loss,
    reason = "test grid indices are small integers"
)]
use glam::{DQuat, DVec3};

use super::super::cloud::CloudBuilder;
use super::*;

fn bumpy(turn: DQuat, shift: DVec3) -> Cloud {
    let height = |x: f64, y: f64| (x * 0.9).sin() * 1.5 + (y * 0.6).cos() * (x * 0.3).sin();
    let at = |i: usize, j: usize| {
        let (x, y) = (i as f64 * 0.5, j as f64 * 0.5);
        turn * DVec3::new(x, y, height(x, y)) + shift
    };
    let mut gather = CloudBuilder::new(1.);
    for i in 0..40 {
        for j in 0..40 {
            gather.add_triangle([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            gather.add_triangle([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    gather.finish()
}

#[test]
fn pair_angles_do_not_change_under_a_rigid_motion() {
    let turn = DQuat::from_axis_angle(DVec3::new(0.3, -0.5, 0.8).normalize(), 1.1);
    let shift = DVec3::new(4., -7., 2.);
    let (p, n) = (
        DVec3::new(0.2, 0.1, 0.),
        DVec3::new(0.1, 0.2, 1.).normalize(),
    );
    let (q, m) = (
        DVec3::new(1.4, -0.3, 0.6),
        DVec3::new(-0.4, 0.1, 0.9).normalize(),
    );
    let here = pair_angles(p, n, q, m).unwrap();
    let there = pair_angles(turn * p + shift, turn * n, turn * q + shift, turn * m).unwrap();
    for (a, b) in here.iter().zip(there) {
        assert!((a - b).abs() < 1e-9, "{a} {b}");
    }
    let back = pair_angles(q, m, p, n).unwrap();
    for (a, b) in here.iter().zip(back) {
        assert!((a - b).abs() < 1e-9, "{a} {b}");
    }
}

#[test]
fn pair_angles_refuse_coincident_points_or_a_parallel_normal() {
    assert!(pair_angles(DVec3::ZERO, DVec3::Z, DVec3::ZERO, DVec3::Z).is_none());
    assert!(pair_angles(DVec3::ZERO, DVec3::Z, DVec3::Z, DVec3::Z).is_none());
    assert!(
        pair_angles(
            DVec3::ZERO,
            DVec3::new(f64::NAN, 0., 1.),
            DVec3::X,
            DVec3::Z
        )
        .is_none()
    );
    assert!(
        pair_angles(
            DVec3::ZERO,
            DVec3::Z,
            DVec3::X,
            DVec3::new(0., f64::NAN, 1.)
        )
        .is_none()
    );
}

#[test]
fn pair_angles_match_from_either_end_when_normal_alignment_ties() {
    let line = DVec3::X;
    let first = DVec3::new(1., 0., 1.).normalize();
    let second = DVec3::new(1., 1., 0.).normalize();
    let forward = pair_angles(DVec3::ZERO, first, line, second).unwrap();
    let backward = pair_angles(line, second, DVec3::ZERO, first).unwrap();
    for (left, right) in forward.into_iter().zip(backward) {
        assert!((left - right).abs() < 1e-12, "{left} vs {right}");
        assert!((0.0..=1.0).contains(&left), "{left}");
    }
}

#[test]
fn pair_angles_match_from_either_end_for_equal_normals() {
    let line = DVec3::X;
    let normal = DVec3::new(1., 0., 1.).normalize();
    let forward = pair_angles(DVec3::ZERO, normal, line, normal).unwrap();
    let backward = pair_angles(line, normal, DVec3::ZERO, normal).unwrap();
    for (left, right) in forward.into_iter().zip(backward) {
        assert!((left - right).abs() < 1e-12, "{left} vs {right}");
        assert!((0.0..=1.0).contains(&left), "{left}");
    }
}

#[test]
fn a_moved_surface_keeps_its_descriptions() {
    let still = bumpy(DQuat::IDENTITY, DVec3::ZERO);
    let moved = bumpy(
        DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
        DVec3::new(100., 0., 0.),
    );
    let a = describe(&still, 1., [3., 6.]);
    let b = describe(&moved, 1., [3., 6.]);
    assert_eq!(a.len(), b.len());
    let mut matched = 0;
    for (ordinal, descriptor) in a.iter().enumerate() {
        let here = still.points[ordinal].position;
        let there =
            DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2) * here + DVec3::new(100., 0., 0.);
        let Some((other, _)) = moved.nearest(there, 0.3) else {
            continue;
        };
        let distance: f32 = descriptor
            .iter()
            .zip(&b[other as usize])
            .map(|(x, y)| (x - y) * (x - y))
            .sum();
        assert!(distance < 0.05, "{distance}");
        matched += 1;
    }
    assert!(matched > a.len() / 2, "{matched} of {}", a.len());
}

#[test]
fn a_stored_descriptor_block_has_unit_squared_length() {
    let cloud = bumpy(DQuat::IDENTITY, DVec3::ZERO);
    let described = describe(&cloud, 1., [3., 6.]);
    let interior = cloud
        .points
        .iter()
        .position(|point| {
            (point.position.x - 10.).abs() < 2. && (point.position.y - 10.).abs() < 2.
        })
        .unwrap();
    let descriptor: &[f32] = &described[interior];
    for block in descriptor.as_chunks::<BINS>().0 {
        let squared: f32 = block.iter().map(|value| value * value).sum();
        assert!(
            (squared - 1.).abs() < 1e-4,
            "a square-root histogram must have unit length: {squared}"
        );
    }
}

#[test]
fn a_surface_read_the_other_way_is_described_differently() {
    let cloud = bumpy(DQuat::IDENTITY, DVec3::ZERO);
    let front = describe(&cloud, 1., [3., 6.]);
    let back = describe(&cloud, -1., [3., 6.]);
    let differing = front
        .iter()
        .zip(&back)
        .filter(|(a, b)| {
            a.iter()
                .zip(b.iter())
                .map(|(x, y)| (x - y) * (x - y))
                .sum::<f32>()
                > 0.05
        })
        .count();
    assert!(differing > front.len() / 2, "{differing}");
}

#[test]
fn a_boundary_deposit_splits_between_the_joining_bins() {
    let mut periodic = [0f64; BINS];
    deposit(&mut periodic, 0., 1., true);
    let mut wrapped = [0f64; BINS];
    deposit(&mut wrapped, 1., 1., true);
    assert_eq!(periodic, wrapped);
    assert!((periodic[0] - 0.5).abs() < 1e-12);
    assert!((periodic[BINS - 1] - 0.5).abs() < 1e-12);
    let mut edge = [0f64; BINS];
    deposit(&mut edge, 0., 1., false);
    assert!((edge[0] - 1.).abs() < 1e-12);
    assert!(edge[1..].iter().all(|&bin| bin.abs() < 1e-12));
}

#[test]
fn pair_angles_stay_rotation_invariant_when_normals_tie() {
    let p = DVec3::ZERO;
    let q = DVec3::X;
    let turn = DQuat::from_rotation_z(std::f64::consts::PI);
    let inv_sqrt2 = 1.0 / 2.0_f64.sqrt();
    let first = DVec3::new(1., 0., 1.).normalize();
    let second = DVec3::new(1., 1., 0.).normalize();
    let tied = [
        5.0 / 8.0,
        f64::midpoint(1.0, -inv_sqrt2),
        f64::midpoint(1.0, inv_sqrt2),
    ];
    let same = [0.5, 0.5, f64::midpoint(1.0, inv_sqrt2)];
    let cases = [
        (
            pair_angles(p, first, q, second).unwrap(),
            tied,
            "tied normals",
        ),
        (
            pair_angles(turn * p, turn * first, turn * q, turn * second).unwrap(),
            tied,
            "tied normals after a half turn",
        ),
        (
            pair_angles(p, first, q, first).unwrap(),
            same,
            "equal normals",
        ),
        (
            pair_angles(turn * p, turn * first, turn * q, turn * first).unwrap(),
            same,
            "equal normals after a half turn",
        ),
    ];
    for (found, wanted, case) in cases {
        for (slot, (value, expected)) in found.into_iter().zip(wanted).enumerate() {
            assert!(
                (value - expected).abs() < 1e-12,
                "{case} slot {slot}: {value} != {expected}"
            );
        }
    }
}
