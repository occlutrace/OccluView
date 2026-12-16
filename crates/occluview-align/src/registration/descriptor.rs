//! Rotation-invariant FPFH descriptors per cloud point at two radii, stored as square roots.

use glam::DVec3;
use rayon::prelude::*;

use super::cloud::Cloud;
use super::solve::positive;

const BINS: usize = 12;

const PER_SCALE: usize = 3 * BINS;

const SCALES: usize = 2;

/// Entries in one descriptor: one block of three angle histograms per scale.
pub(super) const DESCRIPTOR_LEN: usize = PER_SCALE * SCALES;

/// One point's descriptor: square roots of three angle histograms per scale.
pub(super) type Descriptor = [f32; DESCRIPTOR_LEN];

fn normal_precedes(first: DVec3, second: DVec3) -> bool {
    let first = first.to_array();
    let second = second.to_array();
    for index in 0..3 {
        match first[index].total_cmp(&second[index]) {
            std::cmp::Ordering::Less => return true,
            std::cmp::Ordering::Greater => return false,
            std::cmp::Ordering::Equal => {}
        }
    }
    false
}

fn canonical_direction(direction: DVec3) -> DVec3 {
    for component in direction.to_array() {
        if component != 0.0 {
            return if component < 0.0 {
                -direction
            } else {
                direction
            };
        }
    }
    direction
}

/// Three FPFH angles mapped onto the unit interval and equal from either end; `None` when
/// the points coincide or are not finite, or the line is parallel to a normal.
fn pair_angles(point: DVec3, normal: DVec3, other: DVec3, other_normal: DVec3) -> Option<[f64; 3]> {
    if !point.is_finite() || !normal.is_finite() || !other.is_finite() || !other_normal.is_finite()
    {
        return None;
    }
    let line = other - point;
    let length = line.length();
    if !positive(length) {
        return None;
    }
    let mut line = line / length;
    let (along_first, along_second) = (normal.dot(line), other_normal.dot(line));
    let first_length = along_first.abs();
    let second_length = along_second.abs();
    let swap = if first_length < second_length {
        true
    } else if first_length > second_length {
        false
    } else {
        normal_precedes(other_normal, normal)
    };
    let (first, second) = if swap {
        line = -line;
        (other_normal, normal)
    } else {
        (normal, other_normal)
    };
    if first.to_array().map(f64::to_bits) == second.to_array().map(f64::to_bits) {
        line = canonical_direction(line);
    }
    let side = line.cross(first).try_normalize()?;
    let up = first.cross(side);
    let turn = up.dot(second).atan2(first.dot(second));
    Some([
        (turn + std::f64::consts::PI) / std::f64::consts::TAU,
        f64::midpoint(side.dot(second), 1.),
        f64::midpoint(first.dot(line), 1.),
    ])
}

/// Add `weight` split linearly between the two bins around `value`; `value` is clamped to
/// the unit interval and `periodic` joins the ends.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "bin indices and histogram weights stay in small non-negative ranges"
)]
fn deposit(histogram: &mut [f64], value: f64, weight: f64, periodic: bool) {
    let last = (BINS - 1) as f64;
    let place = value.clamp(0., 1.) * BINS as f64 + 0.5;
    let low = place.floor();
    let share = place - low;
    let bin = |above: f64| {
        let index = above - 1.;
        if periodic {
            (if index < 0. {
                last
            } else {
                index % BINS as f64
            }) as usize
        } else {
            index.clamp(0., last) as usize
        }
    };
    histogram[bin(low)] += weight * (1. - share);
    histogram[bin(low + 1.)] += weight * share;
}

/// Each point's neighbors within `radius`, sorted by ordinal so histogram sums keep one order.
fn neighbours(cloud: &Cloud, radius: f64) -> Vec<Vec<(u32, f64)>> {
    cloud
        .points
        .par_iter()
        .enumerate()
        .map(|(ordinal, point)| {
            let mut found = Vec::new();
            cloud.within(point.position, radius, |other, squared| {
                if other as usize != ordinal {
                    found.push((other, squared.sqrt()));
                }
            });
            found.sort_unstable_by_key(|&(other, _)| other);
            found
        })
        .collect()
}

/// One radius: each point's histograms blended with its neighbors' plus its own; `sign`
/// chooses the side read.
fn blended_histograms(cloud: &Cloud, sign: f64, radius: f64) -> Vec<[f64; PER_SCALE]> {
    let near = neighbours(cloud, radius);
    let own: Vec<[f64; PER_SCALE]> = near
        .par_iter()
        .enumerate()
        .map(|(ordinal, found)| {
            let point = &cloud.points[ordinal];
            let mut histogram = [0f64; PER_SCALE];
            for &(other, _) in found {
                let neighbour = &cloud.points[other as usize];
                let Some(angles) = pair_angles(
                    point.position,
                    point.normal * sign,
                    neighbour.position,
                    neighbour.normal * sign,
                ) else {
                    continue;
                };
                for (slot, &value) in angles.iter().enumerate() {
                    deposit(
                        &mut histogram[slot * BINS..(slot + 1) * BINS],
                        value,
                        neighbour.area,
                        slot == 0,
                    );
                }
            }
            normalize(&mut histogram);
            histogram
        })
        .collect();
    near.par_iter()
        .enumerate()
        .map(|(ordinal, found)| {
            let mut histogram = [0f64; PER_SCALE];
            let mut total = 0.;
            for &(other, distance) in found {
                // Half spacing keeps the weight finite at zero distance.
                let weight = cloud.points[other as usize].area / (distance + cloud.spacing * 0.5);
                total += weight;
                for (value, &theirs) in histogram.iter_mut().zip(&own[other as usize]) {
                    *value += theirs * weight;
                }
            }
            if total > 0. {
                for value in &mut histogram {
                    *value /= total;
                }
            }
            for (value, &mine) in histogram.iter_mut().zip(&own[ordinal]) {
                *value += mine;
            }
            normalize(&mut histogram);
            histogram
        })
        .collect()
}

fn normalize(histogram: &mut [f64; PER_SCALE]) {
    for angle in histogram.as_chunks_mut::<BINS>().0 {
        let sum: f64 = angle.iter().sum();
        if sum > 0. {
            for value in angle {
                *value /= sum;
            }
        }
    }
}

/// Describe every point at the given radii in millimeters, one block per scale in input
/// order; `sign` is 1 for the stored normal side and -1 for the opposite.
#[allow(
    clippy::cast_possible_truncation,
    reason = "normalized histogram bins narrow from f64 to f32"
)]
pub(super) fn describe(cloud: &Cloud, sign: f64, radii: [f64; SCALES]) -> Vec<Descriptor> {
    let mut out = vec![[0f32; DESCRIPTOR_LEN]; cloud.points.len()];
    for (scale, radius) in radii.into_iter().enumerate() {
        for (descriptor, histogram) in out.iter_mut().zip(blended_histograms(cloud, sign, radius)) {
            for (value, bin) in descriptor[scale * PER_SCALE..(scale + 1) * PER_SCALE]
                .iter_mut()
                .zip(histogram)
            {
                *value = bin.sqrt() as f32;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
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
            let there = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2) * here
                + DVec3::new(100., 0., 0.);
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
}
