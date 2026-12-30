use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{BUCKET_ITEMS, KeyGroups, MIN_TASK, NO_GROUP, running_total};
use crate::surface::GeometryStop;

/// Keys that repeat near and far, with holes; the third word is often equal.
fn key(item: usize) -> Option<[u32; 3]> {
    let ordinal = u32::try_from(item).unwrap();
    let mixed = ordinal.wrapping_mul(2_654_435_761).rotate_left(11);
    (!item.is_multiple_of(7)).then_some([mixed % 30_011, ordinal / 6 % 5, mixed & 1])
}

fn assert_groups_match_a_map(count: usize) {
    let groups = KeyGroups::build(count, key, || false).unwrap();
    let members = groups.members().unwrap();
    let mut ids = HashMap::new();
    let mut lists: Vec<Vec<u32>> = Vec::new();
    for item in 0..count {
        let expected = key(item).map_or(NO_GROUP, |key| {
            let id = *ids.entry(key).or_insert_with(|| {
                lists.push(Vec::new());
                lists.len() - 1
            });
            lists[id].push(u32::try_from(item).unwrap());
            u32::try_from(id).unwrap()
        });
        assert_eq!(groups.group_of()[item], expected, "item {item} of {count}");
    }
    assert_eq!(groups.first().len(), lists.len());
    for (group, list) in lists.iter().enumerate() {
        assert_eq!(members.of(group), list);
        assert_eq!(groups.first()[group], list[0]);
    }
}

#[test]
fn groups_are_numbered_by_their_first_item_and_list_items_in_order() {
    // One bucket and one task, several buckets, several tasks with a short last one.
    for count in [0, 1, 6, 500, BUCKET_ITEMS * 3, MIN_TASK * 3 + 17] {
        assert_groups_match_a_map(count);
    }
}

#[test]
fn one_thread_and_many_give_the_same_groups() {
    let build = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                KeyGroups::build(MIN_TASK * 4, key, || false)
                    .unwrap()
                    .into_first_and_groups()
            })
    };
    assert_eq!(build(1), build(7));
}

#[test]
fn a_stopped_grouping_reports_the_cancellation() {
    let outcome = KeyGroups::build(100, key, || true);
    assert!(matches!(outcome, Err(GeometryStop::Cancelled)));
}

#[test]
fn a_total_beyond_u32_is_refused() {
    let sizes = [AtomicU32::new(u32::MAX), AtomicU32::new(1)];
    assert_eq!(running_total(&sizes), Err(GeometryStop::ResourceLimit));
    sizes[1].store(0, Ordering::Relaxed);
    assert_eq!(running_total(&sizes), Ok(vec![0, u32::MAX, u32::MAX]));
}
