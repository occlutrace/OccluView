//! What a recorded failure still says after a dropped answer or a rule change.

use occluview_core::{SceneMesh, SceneMeshId};

use super::*;

#[test]
fn dropping_an_answer_does_not_hide_a_recorded_failure() {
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
fn changing_the_patch_rule_clears_the_refused_status() {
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
