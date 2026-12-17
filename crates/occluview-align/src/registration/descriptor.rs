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
mod tests;
