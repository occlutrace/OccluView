//! Workspace loading queue tests: decoder polling, queued loads, and scene keys.

#![allow(
    clippy::expect_used,
    reason = "Loading queue tests assert fixture setup and expected queue states."
)]

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use occluview_core::Scene;

use super::{DecoderPoll, LoadCoordinator};
use crate::app::workspace::id::SceneKey;
use crate::scene_loading::{PendingSceneLoad, SceneLoadMode, SceneLoadRequest};

#[test]
fn retired_decoder_keeps_the_global_slot_until_its_late_result_is_drained() {
    let retired_key = SceneKey::from_raw_for_test(1, 1).expect("retired scene key");
    let replacement_key = SceneKey::from_raw_for_test(1, 2).expect("new scene epoch");
    let other_key = SceneKey::from_raw_for_test(2, 3).expect("other scene key");
    let (sender, receiver) = mpsc::channel();
    let mut coordinator = LoadCoordinator::default();
    coordinator.install_active(PendingSceneLoad {
        scene_key: retired_key,
        paths: vec![PathBuf::from("retired.stl")],
        source: "test",
        mode: SceneLoadMode::Replace,
        started_at: Instant::now(),
        receiver,
        superseded: false,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });
    coordinator.enqueue(SceneLoadRequest {
        scene_key: other_key,
        paths: vec![PathBuf::from("other.stl")],
        source: "test",
        mode: SceneLoadMode::Append,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });

    coordinator.reap_retired(&[replacement_key, other_key]);

    assert!(coordinator.active_for(retired_key));
    assert!(
        coordinator
            .active
            .as_ref()
            .is_some_and(|active| active.superseded)
    );
    assert!(coordinator.take_next_for(other_key, &[]).is_none());

    assert!(sender.send(Ok(Scene::new())).is_ok());
    coordinator.reap_retired(&[replacement_key, other_key]);

    assert!(coordinator.active.is_none());
    assert_eq!(
        coordinator
            .take_next_for(other_key, &[])
            .map(|request| request.scene_key),
        Some(other_key),
        "the next scene may load after the obsolete decoder returns"
    );
}

#[test]
fn blocked_append_does_not_stall_other_scenes_and_per_scene_order_holds() {
    let first = SceneKey::from_raw_for_test(1, 1).expect("first scene key");
    let second = SceneKey::from_raw_for_test(2, 2).expect("second scene key");
    let third = SceneKey::from_raw_for_test(3, 3).expect("third scene key");
    let requested_at = Instant::now();
    let mut coordinator = LoadCoordinator::default();
    for (scene_key, mode, path, offset) in [
        (first, SceneLoadMode::Append, "first-a.stl", 0),
        (first, SceneLoadMode::Append, "first-b.stl", 1),
        (second, SceneLoadMode::Append, "second.stl", 2),
        (third, SceneLoadMode::Append, "third.stl", 3),
    ] {
        coordinator.enqueue(SceneLoadRequest {
            scene_key,
            paths: vec![PathBuf::from(path)],
            source: "test",
            mode,
            content_revision_at_request: 0,
            dirty_at_request: false,
            requested_at: requested_at + Duration::from_millis(offset),
        });
    }

    let blocked = [first];
    assert!(coordinator.take_next_for(third, &blocked).is_none());
    assert_eq!(
        coordinator
            .take_next_for(second, &blocked)
            .map(|request| request.paths[0].clone()),
        Some(PathBuf::from("second.stl")),
        "the earliest eligible other-scene request can start"
    );
    assert_eq!(
        coordinator
            .take_next_for(third, &blocked)
            .map(|request| request.paths[0].clone()),
        Some(PathBuf::from("third.stl")),
        "eligible work retains its global order"
    );
    assert!(coordinator.take_next_for(first, &blocked).is_none());
    assert_eq!(
        coordinator
            .take_next_for(first, &[])
            .map(|request| request.paths[0].clone()),
        Some(PathBuf::from("first-a.stl")),
        "once unblocked, the first scene receives its oldest request first"
    );
    assert_eq!(
        coordinator
            .take_next_for(first, &[])
            .map(|request| request.paths[0].clone()),
        Some(PathBuf::from("first-b.stl")),
        "a later request for a scene never overtakes its earlier Append"
    );
}

#[test]
fn delayed_replace_keeps_only_appends_accepted_after_its_request() {
    let first = SceneKey::from_raw_for_test(1, 1).expect("first scene key");
    let other = SceneKey::from_raw_for_test(2, 2).expect("other scene key");
    let requested_at = Instant::now();
    let mut coordinator = LoadCoordinator::default();
    for (scene_key, mode, path, at) in [
        (
            first,
            SceneLoadMode::Append,
            "before-guard.stl",
            requested_at
                .checked_sub(Duration::from_millis(1))
                .expect("earlier request time"),
        ),
        (
            other,
            SceneLoadMode::Append,
            "other.stl",
            requested_at + Duration::from_millis(1),
        ),
        (
            first,
            SceneLoadMode::Append,
            "after-guard.stl",
            requested_at + Duration::from_millis(2),
        ),
    ] {
        coordinator.enqueue(SceneLoadRequest {
            scene_key,
            paths: vec![PathBuf::from(path)],
            source: "test",
            mode,
            content_revision_at_request: 0,
            dirty_at_request: false,
            requested_at: at,
        });
    }

    coordinator.enqueue(SceneLoadRequest {
        scene_key: first,
        paths: vec![PathBuf::from("replace.stl")],
        source: "test",
        mode: SceneLoadMode::Replace,
        content_revision_at_request: 0,
        dirty_at_request: true,
        requested_at,
    });

    let queue = coordinator
        .queued
        .iter()
        .map(|request| (request.scene_key, request.paths[0].clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        queue,
        vec![
            (first, PathBuf::from("replace.stl")),
            (other, PathBuf::from("other.stl")),
            (first, PathBuf::from("after-guard.stl")),
        ],
        "confirmation keeps the original Replace position and later Append"
    );
}

#[test]
fn lifetime_advance_drops_old_requests_and_rebinds_only_later_appends() {
    let old_key = SceneKey::from_raw_for_test(1, 1).expect("old scene key");
    let new_key = SceneKey::from_raw_for_test(1, 2).expect("new scene epoch");
    let other_key = SceneKey::from_raw_for_test(2, 3).expect("other scene key");
    let requested_at = Instant::now();
    let mut coordinator = LoadCoordinator::default();
    for (scene_key, path, at) in [
        (
            old_key,
            "superseded.stl",
            requested_at
                .checked_sub(Duration::from_millis(1))
                .expect("earlier request time"),
        ),
        (
            other_key,
            "other.stl",
            requested_at + Duration::from_millis(1),
        ),
        (
            old_key,
            "follow-up.stl",
            requested_at + Duration::from_millis(2),
        ),
    ] {
        coordinator.queued.push_back(SceneLoadRequest {
            scene_key,
            paths: vec![PathBuf::from(path)],
            source: "test",
            mode: SceneLoadMode::Append,
            content_revision_at_request: 0,
            dirty_at_request: false,
            requested_at: at,
        });
    }

    coordinator.advance_scene_lifetime_after_replace(old_key, new_key, requested_at);

    assert_eq!(
        coordinator
            .queued
            .iter()
            .map(|request| (request.scene_key, request.paths[0].clone()))
            .collect::<Vec<_>>(),
        vec![
            (other_key, PathBuf::from("other.stl")),
            (new_key, PathBuf::from("follow-up.stl")),
        ],
        "the Replace cannot revive older work or reorder another scene"
    );
}

#[test]
fn superseded_decoder_result_frees_the_slot_and_is_reported() {
    let key = SceneKey::from_raw_for_test(1, 1).expect("scene key");
    let (sender, receiver) = mpsc::channel();
    let mut coordinator = LoadCoordinator::default();
    coordinator.install_active(PendingSceneLoad {
        scene_key: key,
        paths: vec![PathBuf::from("superseded.stl")],
        source: "test",
        mode: SceneLoadMode::Replace,
        started_at: Instant::now(),
        receiver,
        superseded: true,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });

    assert!(sender.send(Ok(Scene::new())).is_ok());
    let locale = crate::i18n::LocaleManager::for_tests();
    assert!(matches!(
        coordinator.poll_decoder(key, &locale),
        DecoderPoll::Superseded
    ));
    assert!(!coordinator.is_busy(), "the slot is free again");
    assert!(coordinator.active_load_for_test().is_none());
    assert!(coordinator.decoded_load_for_test().is_none());
}

#[test]
fn disconnected_decoder_releases_slot_with_loader_error() {
    let key = SceneKey::from_raw_for_test(1, 1).expect("scene key");
    let (sender, receiver) = mpsc::channel();
    let mut coordinator = LoadCoordinator::default();
    coordinator.install_active(PendingSceneLoad {
        scene_key: key,
        paths: vec![PathBuf::from("stopped.stl")],
        source: "test",
        mode: SceneLoadMode::Replace,
        started_at: Instant::now(),
        receiver,
        superseded: false,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });
    assert!(matches!(
        coordinator.poll_decoder(key, &crate::i18n::LocaleManager::for_tests()),
        DecoderPoll::Pending
    ));
    drop(sender);
    let locale = crate::i18n::LocaleManager::for_tests();
    let DecoderPoll::Decoded(decoded) = coordinator.poll_decoder(key, &locale) else {
        panic!("a disconnected decoder should return a decoded error");
    };
    assert_eq!(
        decoded.result.as_ref().err().map(ToString::to_string),
        Some("scene loader stopped before returning a result".to_owned())
    );
    assert!(!coordinator.is_busy());
    assert!(coordinator.active_load_for_test().is_none());
}

/// `LoadCoordinator::enqueue` documents "Insert in `requested_at` order; a Replace
/// retires earlier queued and active work for its scene."  A Replace queued at a later
/// `requested_at` is therefore not earlier work and must survive an older Replace.
#[test]
fn an_older_replace_does_not_retire_a_later_queued_replace() {
    let key = SceneKey::from_raw_for_test(1, 1).expect("scene key");
    let requested_at = Instant::now();
    let mut coordinator = LoadCoordinator::default();

    coordinator.enqueue(SceneLoadRequest {
        scene_key: key,
        paths: vec![PathBuf::from("newer.stl")],
        source: "test",
        mode: SceneLoadMode::Replace,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: requested_at + Duration::from_millis(5),
    });
    coordinator.enqueue(SceneLoadRequest {
        scene_key: key,
        paths: vec![PathBuf::from("older.stl")],
        source: "test",
        mode: SceneLoadMode::Replace,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at,
    });

    assert_eq!(
        coordinator
            .queued
            .iter()
            .map(|request| request.paths[0].clone())
            .collect::<Vec<_>>(),
        vec![PathBuf::from("older.stl"), PathBuf::from("newer.stl")],
        "the later Replace is not earlier work and stays queued behind the older one"
    );
}

/// `enqueue` retires only earlier work for a scene, and the existing queued-Replace
/// test keeps a later Replace behind the older one. When the older Replace commits,
/// the scene moves to a new key, so the later queued Replace must move with that
/// lifetime instead of being discarded with the retired key.
#[test]
fn later_replace_follows_the_new_scene_lifetime() {
    let old_key = SceneKey::from_raw_for_test(1, 1).expect("old scene key");
    let new_key = SceneKey::from_raw_for_test(1, 2).expect("new scene epoch");
    let requested_at = Instant::now();
    let mut coordinator = LoadCoordinator::default();
    for (path, at) in [
        ("newer.stl", requested_at + Duration::from_millis(5)),
        ("older.stl", requested_at),
    ] {
        coordinator.enqueue(SceneLoadRequest {
            scene_key: old_key,
            paths: vec![PathBuf::from(path)],
            source: "test",
            mode: SceneLoadMode::Replace,
            content_revision_at_request: 0,
            dirty_at_request: false,
            requested_at: at,
        });
    }

    let older = coordinator
        .take_next_for(old_key, &[])
        .expect("the older Replace is the earliest queued request");
    assert_eq!(older.paths, vec![PathBuf::from("older.stl")]);
    coordinator.advance_scene_lifetime_after_replace(old_key, new_key, older.requested_at);

    assert_eq!(
        coordinator
            .queued
            .iter()
            .map(|request| (request.scene_key, request.paths[0].clone()))
            .collect::<Vec<_>>(),
        vec![(new_key, PathBuf::from("newer.stl"))],
        "the later Replace must follow the new lifetime rather than be dropped"
    );
}
