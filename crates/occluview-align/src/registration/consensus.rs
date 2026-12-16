//! Motions on which many look-alike pairs agree, best supported first.

use glam::DVec3;
use rayon::prelude::*;

use super::solve::rigid_from_pairs;
use crate::Rigid;

const MIN_APART: f64 = 4.;

const LENGTH_TOLERANCE: f64 = 1.2;

const ANGLE_TOLERANCE: f64 = 0.35;

const SUPPORTERS: usize = 16;

const FOLLOW: f64 = 1.5;

const REFITS: usize = 3;

const MIN_PARTNERS: u32 = 3;

const LEADING: usize = 192;

#[derive(Clone, Copy, Debug)]
pub(super) struct Pairing {
    pub moving: DVec3,
    pub moving_normal: DVec3,
    pub fixed: DVec3,
    pub fixed_normal: DVec3,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Hypothesis {
    pub pose: Rigid,
    pub support: u32,
}

fn agree(a: &Pairing, b: &Pairing, spacing: f64) -> bool {
    let (moving, fixed) = (b.moving - a.moving, b.fixed - a.fixed);
    let (from, to) = (moving.length(), fixed.length());
    if from < MIN_APART * spacing
        || to < MIN_APART * spacing
        || (from - to).abs() > LENGTH_TOLERANCE * spacing
    {
        return false;
    }
    let (moving, fixed) = (moving / from, fixed / to);
    let near = |x: f64, y: f64| (x - y).abs() <= ANGLE_TOLERANCE;
    near(a.moving_normal.dot(moving), a.fixed_normal.dot(fixed))
        && near(b.moving_normal.dot(moving), b.fixed_normal.dot(fixed))
        && near(
            a.moving_normal.dot(b.moving_normal),
            a.fixed_normal.dot(b.fixed_normal),
        )
}

struct AgreementBits {
    words: usize,
    bits: Vec<u64>,
}

impl AgreementBits {
    fn new(pairs: &[Pairing], spacing: f64) -> Self {
        let words = pairs.len().div_ceil(64).max(1);
        let mut bits = vec![0u64; pairs.len() * words];
        bits.par_chunks_mut(words).enumerate().for_each(|(i, row)| {
            for (j, other) in pairs.iter().enumerate() {
                if i != j && agree(&pairs[i], other, spacing) {
                    row[j / 64] |= 1 << (j % 64);
                }
            }
        });
        Self { words, bits }
    }

    fn row(&self, i: usize) -> &[u64] {
        &self.bits[i * self.words..(i + 1) * self.words]
    }

    fn has(&self, i: usize, j: usize) -> bool {
        self.row(i)[j / 64] >> (j % 64) & 1 == 1
    }

    fn partners(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        self.row(i).iter().enumerate().flat_map(|(word, &bits)| {
            (0..64)
                .filter(move |bit| bits >> bit & 1 == 1)
                .map(move |bit| word * 64 + bit)
        })
    }

    fn shared(&self, i: usize, j: usize) -> u32 {
        self.row(i)
            .iter()
            .zip(self.row(j))
            .map(|(a, b)| (a & b).count_ones())
            .sum()
    }
}

/// Up to `limit` motions from `pairs`, best supported first. Drops motions within [`FOLLOW`]
/// spacings of one already found.
pub(super) fn consensus(
    pairs: &[Pairing],
    spacing: f64,
    limit: usize,
    stop: &(dyn Fn() -> bool + Sync),
) -> Vec<Hypothesis> {
    if pairs.len() < 3 || stop() {
        return Vec::new();
    }
    let agreement = AgreementBits::new(pairs, spacing);
    let partner_counts: Vec<u32> = (0..pairs.len())
        .map(|i| agreement.row(i).iter().map(|word| word.count_ones()).sum())
        .collect();
    let mut seeds: Vec<usize> = (0..pairs.len()).collect();
    seeds.sort_by(|&a, &b| partner_counts[b].cmp(&partner_counts[a]).then(a.cmp(&b)));
    let leading = seeds.len().min(LEADING);
    let triple_support: Vec<u64> = seeds[..leading]
        .par_iter()
        .map(|&i| {
            agreement
                .partners(i)
                .map(|j| u64::from(agreement.shared(i, j)))
                .sum()
        })
        .collect();
    let mut order: Vec<usize> = (0..leading).collect();
    order.sort_by(|&a, &b| triple_support[b].cmp(&triple_support[a]).then(a.cmp(&b)));
    let led: Vec<usize> = order.iter().map(|&slot| seeds[slot]).collect();
    seeds[..leading].copy_from_slice(&led);
    let mut taken = vec![false; pairs.len()];
    let mut found: Vec<Hypothesis> = Vec::new();
    let follow = FOLLOW * spacing;
    for seed in seeds {
        if found.len() >= limit || stop() {
            break;
        }
        // Seeds are reordered by triple support within the leading prefix, so
        // their partner counts are no longer monotone here: skip, do not break.
        if partner_counts[seed] < MIN_PARTNERS {
            continue;
        }
        if taken[seed] {
            continue;
        }
        taken[seed] = true;
        let mut partners: Vec<(u32, usize)> = agreement
            .partners(seed)
            .map(|j| (agreement.shared(seed, j), j))
            .collect();
        partners.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        if partners.first().is_none_or(|best| best.0 < MIN_PARTNERS) {
            continue;
        }
        let mut group = vec![seed];
        for &(_, j) in &partners {
            if group.iter().all(|&member| agreement.has(member, j)) {
                group.push(j);
                if group.len() > SUPPORTERS {
                    break;
                }
            }
        }
        let Some(pose) =
            rigid_from_pairs(group.iter().map(|&i| (pairs[i].moving, pairs[i].fixed, 1.)))
        else {
            continue;
        };
        let (pose, followers) = refit_to_followers(pairs, pose, follow);
        for &i in &followers {
            taken[i] = true;
        }
        let support = u32::try_from(followers.len()).unwrap_or(u32::MAX);
        let again = repeats(&found, pairs, pose, follow, pairs.len().div_ceil(64).max(1));
        if support >= MIN_PARTNERS && !again {
            found.push(Hypothesis { pose, support });
        }
    }
    found.sort_by_key(|motion| std::cmp::Reverse(motion.support));
    found
}

fn refit_to_followers(pairs: &[Pairing], mut pose: Rigid, follow: f64) -> (Rigid, Vec<usize>) {
    let followers_near = |pose: Rigid| {
        (0..pairs.len())
            .filter(|&i| {
                pose.apply(pairs[i].moving).distance_squared(pairs[i].fixed) <= follow * follow
            })
            .collect::<Vec<_>>()
    };
    let mut followers = followers_near(pose);
    for _ in 0..REFITS {
        let Some(next) = rigid_from_pairs(
            followers
                .iter()
                .map(|&i| (pairs[i].moving, pairs[i].fixed, 1.)),
        ) else {
            break;
        };
        pose = next;
        followers = followers_near(pose);
    }
    (pose, followers)
}

fn repeats(
    found: &[Hypothesis],
    pairs: &[Pairing],
    pose: Rigid,
    follow: f64,
    stride: usize,
) -> bool {
    found.iter().any(|other| {
        pairs.iter().step_by(stride).all(|pair| {
            other
                .pose
                .apply(pair.moving)
                .distance_squared(pose.apply(pair.moving))
                <= follow * follow
        })
    })
}

#[cfg(test)]
mod tests {
    use glam::{DQuat, DVec3};

    use super::*;

    fn surface(index: u32) -> (DVec3, DVec3) {
        let t = f64::from(index);
        let point = DVec3::new(
            (t * 0.61).sin() * 25.,
            (t * 0.37).cos() * 18.,
            (t * 0.83).sin() * 9.,
        );
        (point, (point + DVec3::new(0., 0., 40.)).normalize())
    }

    fn pairs(truth: Rigid, right: u32, wrong: u32) -> Vec<Pairing> {
        (0..right + wrong)
            .map(|i| {
                let (moving, moving_normal) = surface(i);
                let (to, to_normal) = if i < right {
                    (moving, moving_normal)
                } else {
                    surface(i * 7 + 13)
                };
                Pairing {
                    moving,
                    moving_normal,
                    fixed: truth.apply(to),
                    fixed_normal: truth.rotation * to_normal,
                }
            })
            .collect()
    }

    #[test]
    fn the_motion_of_a_few_right_pairs_is_found_among_many_wrong_ones() {
        let truth = Rigid::new(
            DQuat::from_axis_angle(DVec3::new(0.6, -0.2, 0.7).normalize(), 2.4),
            DVec3::new(30., -12., 8.),
        );
        let all = pairs(truth, 40, 760);
        let found = consensus(&all, 1., 8, &|| false);
        let best = found.first().unwrap();
        assert!(best.support >= 40, "{}", best.support);
        for i in 0..40 {
            let (point, _) = surface(i);
            assert!(best.pose.apply(point).distance(truth.apply(point)) < 0.5);
        }
    }

    #[test]
    fn pairs_without_a_common_motion_give_nothing_strong() {
        let truth = Rigid::IDENTITY;
        let all = pairs(truth, 0, 400);
        let found = consensus(&all, 1., 8, &|| false);
        assert!(found.iter().all(|h| h.support < 12), "{found:?}");
    }

    #[test]
    fn a_stop_request_ends_the_search() {
        let all = pairs(Rigid::IDENTITY, 40, 100);
        assert!(consensus(&all, 1., 8, &|| true).is_empty());
    }

    #[test]
    fn a_stop_request_between_seeds_ends_the_search() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let asked = AtomicUsize::new(0);
        let all = pairs(Rigid::IDENTITY, 40, 100);
        let found = consensus(&all, 1., 8, &|| asked.fetch_add(1, Ordering::Relaxed) >= 1);
        assert!(found.is_empty());
        assert!(asked.load(Ordering::Relaxed) >= 2);
    }

    #[test]
    fn the_motion_limit_caps_the_answer() {
        let all = pairs(Rigid::IDENTITY, 40, 100);
        let found = consensus(&all, 1., 1, &|| false);

        assert_eq!(found.len(), 1);
        assert!(found[0].support >= 40, "{}", found[0].support);
    }

    #[test]
    fn a_motion_within_the_follow_distance_is_a_repeat() {
        let all = pairs(Rigid::IDENTITY, 6, 0);
        let found = [Hypothesis {
            pose: Rigid::IDENTITY,
            support: 6,
        }];
        let edge = Rigid::new(DQuat::IDENTITY, DVec3::new(1.5, 0., 0.));
        let far = Rigid::new(DQuat::IDENTITY, DVec3::new(2., 0., 0.));
        assert!(repeats(&found, &all, edge, 1.5, 1));
        assert!(!repeats(&found, &all, far, 1.5, 1));
    }

    #[test]
    fn refit_returns_the_followers_of_the_pose_it_returns() {
        let follow = 1.0;
        let pairs: Vec<Pairing> = [0.0, 0.0, 0.0, 1.95, 1.7, 1.4]
            .into_iter()
            .map(|z| Pairing {
                moving: DVec3::ZERO,
                moving_normal: DVec3::Z,
                fixed: DVec3::new(0.0, 0.0, z),
                fixed_normal: DVec3::Z,
            })
            .collect();
        let start = Rigid::new(DQuat::IDENTITY, DVec3::new(0.0, 0.0, 1.0));

        let (pose, followers) = refit_to_followers(&pairs, start, follow);

        let expected: Vec<usize> = (0..pairs.len())
            .filter(|&i| {
                pose.apply(pairs[i].moving).distance_squared(pairs[i].fixed) <= follow * follow
            })
            .collect();
        assert_eq!(followers, expected);
    }

    #[test]
    fn pairs_at_the_minimum_apart_distance_agree() {
        let a = Pairing {
            moving: DVec3::ZERO,
            moving_normal: DVec3::Z,
            fixed: DVec3::ZERO,
            fixed_normal: DVec3::Z,
        };
        let at = |x: f64| Pairing {
            moving: DVec3::new(x, 0., 0.),
            moving_normal: DVec3::Z,
            fixed: DVec3::new(x, 0., 0.),
            fixed_normal: DVec3::Z,
        };
        assert!(agree(&a, &at(4.), 1.));
        assert!(!agree(&a, &at(3.999), 1.));
    }
}
