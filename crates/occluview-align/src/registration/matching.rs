//! Pairs of points whose surroundings look alike; the consensus stage decides
//! which pairs agree on one motion.

use rayon::prelude::*;

use super::descriptor::{Descriptor, DESCRIPTOR_LEN};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Match {
    /// Ordinal in the moving cloud.
    pub moving: u32,
    /// Ordinal in the fixed cloud.
    pub fixed: u32,
    /// Sum of squared differences of the two descriptions.
    distance: f32,
    /// Whether the forward and backward search both chose this pair.
    mutual: bool,
}

/// Descriptor entries per distance block.
const BLOCK: usize = 24;

/// Fixed lane count fixes the summation order inside each block.
const SUMS_PER_BLOCK: usize = 8;

// The chunked sums read whole descriptor blocks and whole lanes.
const _: () = assert!(DESCRIPTOR_LEN.is_multiple_of(BLOCK) && BLOCK.is_multiple_of(SUMS_PER_BLOCK));

/// Squared distance, or a value above `limit` once the running sum passes it.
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

/// Closest `to` description for each `stride`-th entry of `from`; entries
/// skipped by the stride are `None`.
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

/// At most `limit` pairs, mutual ones first, then rising distance, ties by
/// moving and then fixed ordinal.
/// `asked` bounds the source descriptors sampled per side; zero still samples the first.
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
        // A mutual pair is already listed from the moving side.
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
mod tests {
    #![expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "synthetic descriptors are built from small integer seeds"
    )]
    use super::*;

    fn description(seed: u32) -> Descriptor {
        let mut out = [0f32; DESCRIPTOR_LEN];
        for (slot, value) in out.iter_mut().enumerate() {
            *value = (((seed * 31 + slot as u32 * 17) % 97) as f32) / 97.;
        }
        out
    }

    #[test]
    fn equal_descriptions_pair_mutually_and_come_first() {
        let moving: Vec<_> = (0..20).map(description).collect();
        let fixed: Vec<_> = (5..40).rev().map(description).collect();
        let matches = match_descriptions(&moving, &fixed, 1_000, 1_000);
        for found in &matches[..15] {
            assert!(found.mutual);
            assert_eq!(found.distance, 0.);
            assert_eq!(moving[found.moving as usize], fixed[found.fixed as usize]);
        }
        assert!(matches[15..].iter().all(|found| found.distance > 0.));
        assert_eq!(match_descriptions(&moving, &fixed, 1_000, 7).len(), 7);
        assert_eq!(matches, match_descriptions(&moving, &fixed, 1_000, 1_000));
    }

    #[test]
    fn an_empty_side_gives_no_pairs() {
        let some: Vec<_> = (0..4).map(description).collect();
        assert!(match_descriptions(&some, &[], 10, 10).is_empty());
        assert!(match_descriptions(&[], &some, 10, 10).is_empty());
    }

    #[test]
    fn a_zero_asked_budget_still_samples_the_first_entry() {
        let moving: Vec<_> = (0..4).map(description).collect();
        let fixed: Vec<_> = (0..4).map(description).collect();
        let matches = match_descriptions(&moving, &fixed, 0, 10);
        assert_eq!(matches.len(), 1);
        assert_eq!((matches[0].moving, matches[0].fixed), (0, 0));
        assert!(matches[0].mutual);
    }
}
