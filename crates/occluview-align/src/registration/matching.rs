//! Candidate point pairs from local descriptors; the consensus stage picks the motion.

use rayon::prelude::*;

use super::descriptor::{DESCRIPTOR_LEN, Descriptor};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Match {
    pub moving: u32,
    pub fixed: u32,
    distance: f32,
    mutual: bool,
}

const BLOCK: usize = 24;

const SUMS_PER_BLOCK: usize = 8;

// The chunked sums read whole descriptor blocks and whole lanes.
const _: () = assert!(DESCRIPTOR_LEN.is_multiple_of(BLOCK) && BLOCK.is_multiple_of(SUMS_PER_BLOCK));

fn bounded_distance(a: &Descriptor, b: &Descriptor, limit: f32) -> f32 {
    let mut total = 0f32;
    for (left, right) in a
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .zip(b.as_chunks::<BLOCK>().0)
    {
        let mut lanes = [0f32; SUMS_PER_BLOCK];
        for (xs, ys) in left
            .as_chunks::<SUMS_PER_BLOCK>()
            .0
            .iter()
            .zip(right.as_chunks::<SUMS_PER_BLOCK>().0)
        {
            for lane in 0..SUMS_PER_BLOCK {
                let difference = xs[lane] - ys[lane];
                lanes[lane] += difference * difference;
            }
        }
        total += lanes.iter().sum::<f32>();
        if total > limit {
            break;
        }
    }
    total
}

fn nearest_descriptions(
    from: &[Descriptor],
    to: &[Descriptor],
    stride: usize,
) -> Vec<Option<(u32, f32)>> {
    from.par_iter()
        .enumerate()
        .map(|(ordinal, description)| {
            if !ordinal.is_multiple_of(stride) {
                return None;
            }
            let mut best: Option<(u32, f32)> = None;
            for (other, theirs) in to.iter().enumerate() {
                let limit = best.map_or(f32::INFINITY, |(_, found)| found);
                let distance = bounded_distance(description, theirs, limit);
                if distance < limit {
                    best = Some((u32::try_from(other).unwrap_or(u32::MAX), distance));
                }
            }
            best
        })
        .collect()
}

/// Nearest-neighbor matches in both directions, sampled at most `asked` per side (zero means
/// one); mutual first, then distance and indices, at most `limit`.
pub(super) fn match_descriptions(
    moving: &[Descriptor],
    fixed: &[Descriptor],
    asked: usize,
    limit: usize,
) -> Vec<Match> {
    let stride = |count: usize| count.div_ceil(asked.max(1)).max(1);
    let forward = nearest_descriptions(moving, fixed, stride(moving.len()));
    let backward = nearest_descriptions(fixed, moving, stride(fixed.len()));
    let mut matches = Vec::with_capacity(moving.len() + fixed.len());
    for (ordinal, found) in forward.iter().enumerate() {
        let Some((other, distance)) = *found else {
            continue;
        };
        let moving = u32::try_from(ordinal).unwrap_or(u32::MAX);
        let mutual = backward
            .get(other as usize)
            .is_some_and(|back| back.is_some_and(|(back, _)| back == moving));
        matches.push(Match {
            moving,
            fixed: other,
            distance,
            mutual,
        });
    }
    for (ordinal, found) in backward.iter().enumerate() {
        let Some((other, distance)) = *found else {
            continue;
        };
        let fixed = u32::try_from(ordinal).unwrap_or(u32::MAX);
        let mutual = forward
            .get(other as usize)
            .is_some_and(|there| there.is_some_and(|(there, _)| there == fixed));
        if !mutual {
            matches.push(Match {
                moving: other,
                fixed,
                distance,
                mutual,
            });
        }
    }
    matches.sort_by(|a, b| {
        b.mutual
            .cmp(&a.mutual)
            .then(a.distance.total_cmp(&b.distance))
            .then(a.moving.cmp(&b.moving))
            .then(a.fixed.cmp(&b.fixed))
    });
    matches.truncate(limit);
    matches
}

#[cfg(test)]
mod tests;
