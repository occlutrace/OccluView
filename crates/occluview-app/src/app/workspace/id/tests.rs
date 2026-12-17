#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "Identity tests unwrap fixed allocation results and assert expected values."
)]
use std::num::NonZeroU64;

use super::{IdAllocator, PaneId, SceneId, SceneKey};

#[test]
fn each_identity_domain_is_monotonic_and_scene_epoch_is_fresh() {
    let mut ids = IdAllocator::new();
    let first_scene = ids.allocate_scene().unwrap();
    let first_pane = ids.allocate_pane_id().unwrap();
    let second_scene_id = ids.allocate_scene_id().unwrap();
    let second_scene = ids.allocate_scene_key(second_scene_id).unwrap();
    let restored = ids.allocate_scene_key(first_scene.id).unwrap();

    assert_eq!(first_scene.id.get(), 1);
    assert_eq!(first_pane.get(), 1);
    assert_eq!(second_scene.id.get(), 2);
    assert_eq!(first_scene.epoch.get(), 1);
    assert_eq!(second_scene.epoch.get(), 2);
    assert_eq!(restored.id, first_scene.id);
    assert_ne!(restored.epoch, first_scene.epoch);
}

#[test]
fn test_constructor_rejects_zero() {
    assert_eq!(SceneId::from_raw_for_test(0), None);
}

#[test]
fn new_with_initial_scene_reserves_one_and_starts_allocation_at_two() {
    let (mut ids, key, pane) = IdAllocator::new_with_initial_scene();
    assert_eq!(key, SceneKey::INITIAL);
    assert_eq!(pane, PaneId::INITIAL);

    let scene = ids.allocate_scene().unwrap();
    assert_eq!(scene.id.get(), 2);
    assert_eq!(scene.epoch.get(), 2);
    assert_eq!(ids.allocate_pane_id().unwrap().get(), 2);
    assert_eq!(ids.allocate_scene_epoch().unwrap().get(), 3);
}

#[test]
fn exhausted_counter_does_not_wrap_or_reissue_an_identity() {
    let mut ids = IdAllocator {
        scene: NonZeroU64::new(u64::MAX),
        pane: NonZeroU64::new(1),
        epoch: NonZeroU64::new(1),
    };
    assert_eq!(ids.allocate_scene_id().unwrap().get(), u64::MAX);
    assert!(ids.allocate_scene_id().is_err());
}
