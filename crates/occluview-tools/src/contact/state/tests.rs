//! Tests for contact state.

#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use occluview_contact::{CLINICAL, ContactStats, LOAD_MAX_MM, LOAD_MIN_MM, TIGHTNESS};
use occluview_core::{SceneMesh, SceneMeshId};

use super::*;
use crate::contact::contact_job_keys;
use crate::contact::test_fixtures::{field, request, scene_of, slab};
use crate::contact::worker::ContactFailure;

#[test]
fn choosing_another_antagonist_drops_the_measurement_it_replaces() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0), slab(9.0, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats::default(),
    ));

    assert!(state.set_antagonist(ids[2]), "the pair moved");
    assert!(
        !state.set_antagonist(ids[2]),
        "choosing the same layer twice changes nothing"
    );
    assert!(
        state.fields().is_empty(),
        "the previous pair's colours are dropped"
    );
    assert!(state.measured_keys().is_none());
    assert!(
        state.pending_request().is_none(),
        "and the viewer is not waiting for an answer about the previous pair"
    );
    assert_eq!(
        state.status(),
        Some(ContactStatus::Measuring),
        "the new pair is being measured, not left as the previous result"
    );
}

#[test]
fn a_display_change_produces_no_new_job_keys() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats::default(),
    ));
    assert!(state.set_load_mm(0.4), "the slider moved");
    assert!(
        state.set_mode(ContactMode::Approach),
        "the reading switched"
    );
    assert_eq!(
        state.measured_keys(),
        Some(keys),
        "neither the slider nor the reading may invalidate a measurement"
    );
    assert_eq!(state.load_mm(), ContactMode::Approach.law().load_mm);
}

#[test]
fn a_reading_is_forgotten_when_a_scan_leaves_the_scene() {
    let mut scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let mut state = ContactState::default();
    state.open(ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    });
    assert!(state.forget_missing(&scene).is_empty(), "both are present");
    scene.remove(1);
    assert_eq!(state.forget_missing(&scene), vec![ids[0]]);
    assert!(!state.is_open());
}

#[test]
fn the_load_depth_is_clamped_to_the_panel_range() {
    let mut state = ContactState::default();
    state.set_load_mm(99.0);
    assert_eq!(state.load_mm(), LOAD_MAX_MM);
    state.set_load_mm(-1.0);
    assert_eq!(state.load_mm(), LOAD_MIN_MM);
    assert!(!state.set_load_mm(f64::NAN), "a NaN is not a depth");
    assert_eq!(state.load_mm(), LOAD_MIN_MM);
}

#[test]
fn opening_a_reading_resets_the_load_depth_to_the_law() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let mut state = ContactState::default();
    state.set_load_mm(0.55);
    state.open(ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    });
    assert_eq!(state.load_mm(), TIGHTNESS.load_mm);
}

#[test]
fn switching_the_reading_takes_its_own_load_depth() {
    let mut state = ContactState::default();
    assert!(state.set_mode(ContactMode::Approach));
    assert_eq!(state.load_mm(), CLINICAL.load_mm);
    assert_eq!(state.scale().law().id, "clinical");
}

#[test]
fn a_refusal_is_not_retried_until_something_changes() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    assert!(
        state.needs_measurement(keys),
        "a fresh reading has to measure"
    );

    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(
        !state.needs_measurement(keys),
        "a job already in flight must not be queued twice"
    );

    assert!(
        state.mark_failed(1, keys, ContactFailure::NoSurface),
        "the failure answers the request that was in flight"
    );
    assert!(
        !state.needs_measurement(keys),
        "a refusal must not be retried on the next frame"
    );

    // Changing the patch rule changes the keys, so it earns a retry.
    assert!(state.set_flatten_patches(true));
    let retry = contact_job_keys(&scene, pair, true).expect("a pair in the scene");
    assert!(state.needs_measurement(retry));

    state.mark_submitted(request(2, retry, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(2, retry, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats::default(),
    ));
    assert!(!state.needs_measurement(retry));
}

#[test]
fn the_unreadable_scan_status_names_the_right_scan() {
    assert_ne!(
        ContactStatus::SubjectUnusable.key(),
        ContactStatus::AntagonistUnusable.key()
    );
}

#[test]
fn only_a_refusal_offers_a_retry() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    assert!(!state.refused(), "a fresh reading is not a refusal");
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats::default(),
    ));
    assert!(!state.refused(), "a reading that landed is not a refusal");
    state.status_override(ContactStatus::NoOverlap);
    assert!(
        !state.refused(),
        "two scans too far apart is an answer, not a failure"
    );
    state.status_override(ContactStatus::SubjectUnusable);
    assert!(
        !state.refused(),
        "a hidden scan is fixed by showing it, not by measuring again"
    );
    state.mark_submitted(request(9, keys, pair), ContactStatus::Measuring);
    assert!(state.mark_failed(9, keys, ContactFailure::WorkerFailed));
    assert!(state.refused(), "a job that produced nothing earns a retry");
}

#[test]
fn a_hand_drag_holds_the_reading_back_and_takes_the_marks_down() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.1),
        ContactStats::default(),
    ));
    assert_eq!(state.fields().len(), 2);

    state.hold_for_drag();
    assert!(
        state.fields().is_empty(),
        "the marks come down with the drag"
    );
    assert!(
        !state.needs_measurement(keys),
        "and nothing is measured while the scan is still moving"
    );
    assert_eq!(
        state.status(),
        Some(ContactStatus::Remeasuring),
        "the panel says why the map went away"
    );

    state.resume_after_drag();
    assert!(
        state.needs_measurement(keys),
        "when the drag ends the reading runs once against where the scan landed"
    );
}

#[test]
fn a_held_completion_is_refused_and_can_be_retried_after_the_drag() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let request = request(1, keys, pair);
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request, ContactStatus::Measuring);

    state.hold_for_drag();
    assert!(
        !state.store_measured(
            request,
            field(pair.subject, -0.05),
            field(pair.antagonist, 0.05),
            ContactStats::default(),
        ),
        "a matching late answer must not restore fields during a drag"
    );
    assert!(state.fields().is_empty());
    assert_eq!(state.pending_request(), Some(request));

    state.mark_answer_dropped(request.request_id, request.keys);
    assert!(state.pending_request().is_none());
    assert!(
        !state.needs_measurement(keys),
        "held state still blocks retries until the drag ends"
    );
    state.resume_after_drag();
    assert!(
        state.needs_measurement(keys),
        "dropping the held answer must leave the settled scene eligible for retry"
    );
}

#[test]
fn clearing_an_unusable_status_drops_the_statistics_with_the_fields() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats {
            contact_area_mm2: 1.5,
            ..ContactStats::default()
        },
    ));
    state.status_override(ContactStatus::AntagonistUnusable);

    assert!(state.clear_status_override());
    assert!(state.fields().is_empty());
    assert!(
        state.stats().is_none(),
        "the panel must not show numbers for a reading that was dropped"
    );
}

#[test]
fn clearing_an_unusable_status_without_a_reading_leaves_no_status() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let mut state = ContactState::default();
    state.open(pair);

    assert!(!state.clear_status_override(), "nothing was overridden");
    state.status_override(ContactStatus::AntagonistUnusable);

    assert!(state.clear_status_override());
    assert_eq!(
        state.status(),
        None,
        "no stored fields means no remeasure sentence"
    );
}

#[test]
fn closing_a_reading_closes_its_details_popover() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let mut state = ContactState::default();
    state.open(pair);
    state.toggle_details();
    assert!(state.details_open());
    assert!(state.close().is_some(), "the reading was open");
    assert!(
        !state.details_open(),
        "closing the reading closes the details popover"
    );
}

#[test]
fn clearing_a_non_unusable_override_keeps_the_sentence() {
    let mut state = ContactState::default();
    state.status_override(ContactStatus::NoOverlap);

    assert!(state.clear_status_override());
    assert_eq!(
        state.status(),
        Some(ContactStatus::NoOverlap),
        "a no-overlap answer stays until the reading changes"
    );
    assert!(
        !state.clear_status_override(),
        "the override is released after one clear"
    );
}

#[test]
fn switching_the_patch_rule_back_clears_the_refusal_for_the_old_keys() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.mark_failed(1, keys, ContactFailure::NoSurface));
    assert!(state.set_flatten_patches(true));
    assert!(state.set_flatten_patches(false));
    assert!(
        state.needs_measurement(keys),
        "returning to the old patch rule must retry those keys"
    );
}

#[test]
fn replacing_an_overridden_status_ends_the_override() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.status_override(ContactStatus::NoOverlap);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(!state.has_status_override());
    state.status_override(ContactStatus::SubjectUnusable);
    state.close();
    assert!(!state.has_status_override());
}

#[test]
fn opening_and_closing_a_reading_release_a_stale_hand_drag_hold() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.hold_for_drag();
    assert!(!state.needs_measurement(keys));

    state.open(pair);
    assert!(
        state.needs_measurement(keys),
        "a fresh reading must not inherit a previous drag hold"
    );

    state.hold_for_drag();
    state.close();
    state.open(pair);
    assert!(
        state.needs_measurement(keys),
        "reopening after close must measure even if a drag held the old reading"
    );
}

#[test]
fn clearing_an_unusable_override_restores_the_previous_failure() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.mark_failed(1, keys, ContactFailure::NoSurface));
    state.status_override(ContactStatus::SubjectUnusable);

    assert!(state.clear_status_override());
    assert_eq!(
        state.status(),
        Some(ContactStatus::Failed(ContactFailure::NoSurface)),
        "showing the scan again must not hide the failure that stopped measurement"
    );
    assert!(state.refused());
}

#[test]
fn forgetting_a_measured_reading_only_repaints_layers_still_present() {
    let mut scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats::default(),
    ));
    scene.remove(0);

    assert_eq!(
        state.forget_missing(&scene),
        vec![ids[1]],
        "only the opponent still exists and needs repainting"
    );
    assert!(!state.is_open());
}

#[test]
fn audit_tools_116_1_dropping_an_answer_does_not_hide_a_recorded_failure() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let moved_keys = contact_job_keys(&scene, pair, true).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.mark_failed(1, keys, ContactFailure::NoSurface));
    state.mark_submitted(request(2, moved_keys, pair), ContactStatus::Measuring);
    state.mark_answer_dropped(2, moved_keys);

    assert!(
        !state.needs_measurement(keys),
        "the recorded failure still covers the original keys"
    );
    assert_eq!(
        state.status(),
        Some(ContactStatus::Failed(ContactFailure::NoSurface)),
        "a dropped answer must not set Remeasuring while a recorded failure blocks the retry"
    );
    assert!(
        state.refused(),
        "the recorded refusal must stay visible to the panel"
    );
}

#[test]
fn audit_tools_116_2_changing_the_patch_rule_clears_the_refused_status() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.mark_failed(1, keys, ContactFailure::NoSurface));
    assert!(state.refused(), "fixture: the failure is showing");

    assert!(state.set_flatten_patches(true));
    assert!(
        !state.refused(),
        "set_flatten_patches documents that it clears a prior failure"
    );
}
