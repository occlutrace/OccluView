//! Items with equal keys, gathered on every core and numbered by first appearance.

use std::sync::atomic::{AtomicU32, Ordering};

use rayon::prelude::*;

use super::GeometryStop;
use super::parallel::{atomics, filled, plain};

/// Items one task reads at least, and tasks at most: the tables between tasks and buckets
/// must stay small next to the items.
const MIN_TASK: usize = 1 << 16;
const MAX_TASKS: usize = 128;

/// Items per bucket aimed at, so that a bucket sorts inside one core's own cache.
const BUCKET_ITEMS: usize = 1 << 14;
const MAX_BUCKETS: usize = 1 << 11;

/// Marks an item that belongs to no group.
pub const NO_GROUP: u32 = u32::MAX;

/// Marks the lowest item of a group until the groups are numbered.
const LEADER: u32 = u32::MAX - 1;

/// Groups of items with equal keys. Group ids follow the lowest item of each group, so they
/// depend on the keys alone and not on the threads.
#[derive(Debug)]
pub struct KeyGroups {
    /// Key above the item in the low 32 bits. A bucket holds whole groups and is sorted.
    sorted: Vec<u128>,
    bucket_sizes: Vec<usize>,
    group_of: Vec<u32>,
    first: Vec<u32>,
}

/// The items of every group, ascending: group `g` is `items[starts[g]..starts[g + 1]]`.
#[derive(Debug)]
pub(super) struct Members {
    starts: Vec<u32>,
    items: Vec<u32>,
}

impl Members {
    pub(super) fn of(&self, group: usize) -> &[u32] {
        &self.items[self.starts[group] as usize..self.starts[group + 1] as usize]
    }
}

fn item_of(entry: u128) -> usize {
    (entry & 0xFFFF_FFFF) as usize
}

/// Bucket choice only: equal keys must meet, unequal ones may.
fn spread(key: [u32; 3]) -> usize {
    let low = u64::from(key[0]) | (u64::from(key[1]) << 32);
    let mixed = low.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ u64::from(key[2]).wrapping_mul(0xd6e8_feb8_6659_fd93);
    ((mixed ^ (mixed >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93) >> 40) as usize
}

impl KeyGroups {
    /// Group the items `0..count` by `key`; an item without a key stays out. `key` is asked
    /// twice per item and must answer the same. `stopped` is asked between and inside the passes.
    ///
    /// # Errors
    /// `Cancelled` when `stopped` says so, `ResourceLimit` for a refused allocation or more
    /// items than a `u32` can name.
    pub fn build(
        count: usize,
        key: impl Fn(usize) -> Option<[u32; 3]> + Sync,
        stopped: impl Fn() -> bool + Sync,
    ) -> Result<Self, GeometryStop> {
        if count >= LEADER as usize {
            return Err(GeometryStop::ResourceLimit);
        }
        let (mut sorted, bucket_sizes) = bucketed(count, &key, &stopped)?;
        buckets_mut(&mut sorted, &bucket_sizes)
            .into_par_iter()
            .for_each(|bucket| {
                if !stopped() {
                    bucket.sort_unstable();
                }
            });
        if stopped() {
            return Err(GeometryStop::Cancelled);
        }

        let group_of = atomics(count, NO_GROUP)?;
        for_each_run(&sorted, &bucket_sizes, |run| {
            group_of[item_of(run[0])].store(LEADER, Ordering::Relaxed);
        });
        let first: Vec<u32> = group_of
            .par_iter()
            .enumerate()
            .filter(|(_, group)| group.load(Ordering::Relaxed) == LEADER)
            .map(|(item, _)| narrow(item))
            .collect();
        first.par_iter().enumerate().for_each(|(group, &item)| {
            group_of[item as usize].store(narrow(group), Ordering::Relaxed);
        });
        for_each_run(&sorted, &bucket_sizes, |run| {
            let group = group_of[item_of(run[0])].load(Ordering::Relaxed);
            for &entry in &run[1..] {
                group_of[item_of(entry)].store(group, Ordering::Relaxed);
            }
        });
        if stopped() {
            return Err(GeometryStop::Cancelled);
        }
        Ok(Self {
            sorted,
            bucket_sizes,
            group_of: plain(group_of),
            first,
        })
    }

    /// The lowest item of every group, ascending; its length is the number of groups.
    #[must_use]
    pub fn first(&self) -> &[u32] {
        &self.first
    }

    /// The group of every item, [`NO_GROUP`] for an item without a key.
    #[must_use]
    pub fn group_of(&self) -> &[u32] {
        &self.group_of
    }

    /// Release the sorting table and keep the lowest items and the group of every item.
    #[must_use]
    pub fn into_first_and_groups(self) -> (Vec<u32>, Vec<u32>) {
        (self.first, self.group_of)
    }

    /// List the items of every group.
    pub(super) fn members(&self) -> Result<Members, GeometryStop> {
        let sizes = atomics(self.first.len(), 0)?;
        let group = |run: &[u128]| self.group_of[item_of(run[0])] as usize;
        for_each_run(&self.sorted, &self.bucket_sizes, |run| {
            sizes[group(run)].store(narrow(run.len()), Ordering::Relaxed);
        });
        let starts = running_total(&sizes)?;
        let items = atomics(self.sorted.len(), 0)?;
        for_each_run(&self.sorted, &self.bucket_sizes, |run| {
            let start = starts[group(run)] as usize;
            for (slot, &entry) in items[start..start + run.len()].iter().zip(run) {
                slot.store(narrow(item_of(entry)), Ordering::Relaxed);
            }
        });
        Ok(Members {
            starts,
            items: plain(items),
        })
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "the item count is checked against u32 before any item is named"
)]
fn narrow(value: usize) -> u32 {
    value as u32
}

/// Where each list starts when lists of these sizes stand one after another, and the total.
/// `ResourceLimit` when the total does not fit `u32`.
pub(super) fn running_total(sizes: &[AtomicU32]) -> Result<Vec<u32>, GeometryStop> {
    let mut starts = Vec::new();
    starts
        .try_reserve_exact(sizes.len() + 1)
        .map_err(|_| GeometryStop::ResourceLimit)?;
    let mut total = 0u32;
    starts.push(total);
    for size in sizes {
        total = total
            .checked_add(size.load(Ordering::Relaxed))
            .ok_or(GeometryStop::ResourceLimit)?;
        starts.push(total);
    }
    Ok(starts)
}

/// Entries laid out bucket by bucket, unsorted, with the size of every bucket.
fn bucketed(
    count: usize,
    key: &(impl Fn(usize) -> Option<[u32; 3]> + Sync),
    stopped: &(impl Fn() -> bool + Sync),
) -> Result<(Vec<u128>, Vec<usize>), GeometryStop> {
    let buckets = (count / BUCKET_ITEMS)
        .next_power_of_two()
        .clamp(1, MAX_BUCKETS);
    let task = MIN_TASK.max(count.div_ceil(MAX_TASKS));
    let tasks = count.div_ceil(task);
    let items = |index: usize| index * task..((index + 1) * task).min(count);
    let counts: Vec<Vec<usize>> = (0..tasks)
        .into_par_iter()
        .map(|index| {
            let mut counts = vec![0; buckets];
            if !stopped() {
                for key in items(index).filter_map(key) {
                    counts[spread(key) & (buckets - 1)] += 1;
                }
            }
            counts
        })
        .collect();
    if stopped() {
        return Err(GeometryStop::Cancelled);
    }
    let bucket_sizes: Vec<usize> = (0..buckets)
        .map(|bucket| counts.iter().map(|counts| counts[bucket]).sum())
        .collect();
    let mut entries = filled(bucket_sizes.iter().sum(), 0u128)?;
    // Every task owns one stretch of every bucket.
    let mut lanes: Vec<Vec<_>> = (0..tasks).map(|_| Vec::with_capacity(buckets)).collect();
    let mut rest = entries.as_mut_slice();
    for bucket in 0..buckets {
        for (lane, counts) in lanes.iter_mut().zip(&counts) {
            let (stretch, after) = rest.split_at_mut(counts[bucket]);
            lane.push(stretch.iter_mut());
            rest = after;
        }
    }
    lanes
        .into_par_iter()
        .enumerate()
        .for_each(|(index, mut lane)| {
            if stopped() {
                return;
            }
            for item in items(index) {
                if let Some(key) = key(item)
                    && let Some(slot) = lane[spread(key) & (buckets - 1)].next()
                {
                    let [a, b, c] = key.map(u128::from);
                    *slot = (a << 96) | (b << 64) | (c << 32) | item as u128;
                }
            }
        });
    if stopped() {
        return Err(GeometryStop::Cancelled);
    }
    Ok((entries, bucket_sizes))
}

fn buckets_mut<'a>(mut entries: &'a mut [u128], sizes: &[usize]) -> Vec<&'a mut [u128]> {
    let mut buckets = Vec::with_capacity(sizes.len());
    for &size in sizes {
        let (bucket, after) = entries.split_at_mut(size);
        buckets.push(bucket);
        entries = after;
    }
    buckets
}

/// Visit every stretch of equal keys, on every core and in no set order.
fn for_each_run(entries: &[u128], sizes: &[usize], visit: impl Fn(&[u128]) + Sync) {
    let mut buckets = Vec::with_capacity(sizes.len());
    let mut rest = entries;
    for &size in sizes {
        let (bucket, after) = rest.split_at(size);
        buckets.push(bucket);
        rest = after;
    }
    buckets.into_par_iter().for_each(|bucket| {
        for run in bucket.chunk_by(|a, b| a >> 32 == b >> 32) {
            visit(run);
        }
    });
}

#[cfg(test)]
mod tests;
