//! Contact worker answer tests: stale answers, failures, retries, and drag holds.

use std::sync::Arc;
use std::time::Duration;

use glam::{Affine3A, Vec3};

use crate::app::app_test_support::test_app;
use crate::contact::state::ContactStatus;
use crate::contact::worker::{ContactFailure, ContactWorker};

use super::{
    deliver_answer, deliver_measured_answer, open_contacts_on, pending, three_layer_scene,
    wait_for_contact_worker,
};

#[test]
fn an_answer_for_a_superseded_reading_is_not_applied_to_the_current_one() {
    let mut app = test_app("contact-superseded-reading");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let superseded = pending(&app);

    assert!(open_contacts_on(&mut app, third));
    let current = pending(&app);
    assert_ne!(
        superseded.request_id, current.request_id,
        "asking again is a new request"
    );
    assert_ne!(superseded.keys, current.keys, "about different surfaces");

    deliver_answer(&app, superseded, ContactFailure::NoSurface);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.contacts.status(),
        Some(ContactStatus::Measuring),
        "the new reading is still measuring; a refusal that belongs to the \
         previous one must not write its sentence"
    );
    assert!(
        !app.workspace.scenes[0].tools.contacts.refused(),
        "and must not offer the operator a retry for it"
    );
    assert_eq!(
        app.workspace.scenes[0]
            .tools
            .contacts
            .pending_request()
            .map(|request| request.request_id),
        Some(current.request_id),
        "this reading is still waiting for the answer it asked for"
    );
}

#[test]
fn an_answer_measured_before_the_scan_moved_is_not_applied() {
    let mut app = test_app("contact-moved-under-hold");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let request = pending(&app);

    app.workspace.scenes[0]
        .document
        .live_scene_mut()
        .expect("scene")
        .meshes_mut()[0]
        .transform = Affine3A::from_translation(Vec3::new(0.0, 0.0, 2.0));
    app.workspace.scenes[0].tools.contacts.hold_for_drag();
    assert!(
        app.workspace.scenes[0].tools.contacts.fields().is_empty(),
        "the hold clears them"
    );

    deliver_measured_answer(&app, request);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.contacts.status(),
        Some(ContactStatus::Remeasuring),
        "the reading is still held, and an answer from before the move must not \
         replace what the panel is saying"
    );
    assert!(
        !app.workspace.scenes[0].tools.contacts.refused(),
        "nor leave a refusal behind for a pose the operator has already left"
    );
    assert!(app.workspace.scenes[0].tools.contacts.fields().is_empty());
}

#[test]
fn a_reading_replaces_a_worker_that_could_not_start() {
    let mut app = test_app("contact-no-executor");
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0]
        .tools
        .contacts
        .install_worker_for_tests(ContactWorker::spawn_failing());

    assert!(open_contacts_on(&mut app, first));

    assert!(
        app.workspace.scenes[0]
            .tools
            .contacts
            .worker()
            .is_some_and(|worker| !worker.has_failed()),
        "the reading must reach a worker that can run"
    );
    assert!(
        app.workspace.scenes[0]
            .tools
            .contacts
            .pending_request()
            .is_some(),
        "and the measurement it submitted must be waiting, not abandoned"
    );
}

#[test]
fn a_worker_that_dies_with_a_job_in_flight_releases_the_reading() {
    let mut app = test_app("contact-worker-died");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0]
        .tools
        .contacts
        .install_worker_for_tests(ContactWorker::spawn_panicking());

    assert!(open_contacts_on(&mut app, first));
    let keys = pending(&app).keys;

    assert!(
        wait_for_contact_worker(&app, Duration::from_secs(10)),
        "the contact worker reports output or failure"
    );
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    assert!(
        !app.workspace.scenes[0].tools.contacts.is_busy(),
        "the bar must stop spinning when its worker is gone"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.contacts.status(),
        Some(ContactStatus::Failed(ContactFailure::WorkerFailed)),
        "and it must say the reading failed"
    );
    assert!(
        app.workspace.scenes[0].tools.contacts.refused(),
        "with the retry a refusal earns, instead of an endless spinner"
    );
    assert!(
        !app.workspace.scenes[0]
            .tools
            .contacts
            .needs_measurement(keys),
        "a dead worker must not be retried every frame"
    );
}

#[test]
fn read_again_after_a_worker_death_reaches_a_new_worker() {
    let mut app = test_app("contact-retry-after-death");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0]
        .tools
        .contacts
        .install_worker_for_tests(ContactWorker::spawn_panicking());

    assert!(open_contacts_on(&mut app, first));
    assert!(
        wait_for_contact_worker(&app, Duration::from_secs(10)),
        "the contact worker reports output or failure"
    );
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);
    assert!(
        app.workspace.scenes[0].tools.contacts.refused(),
        "the death is reported"
    );

    // The retry chip's action, as the bar wires it.
    app.workspace.scenes[0].tools.contacts.forget_failure();
    app.active_context()
        .expect("live test scene")
        .submit_contacts_job();

    assert!(
        app.workspace.scenes[0]
            .tools
            .contacts
            .pending_request()
            .is_some(),
        "the retry must reach a worker that can run it"
    );
    assert!(
        !app.workspace.scenes[0].tools.contacts.refused(),
        "and it must not report the old worker's failure again"
    );
}

#[test]
fn showing_a_scan_again_clears_the_unusable_sentence() {
    let mut app = test_app("contact-unusable-clears");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    assert!(
        wait_for_contact_worker(&app, Duration::from_secs(10)),
        "the contact worker reports output or failure"
    );
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    app.workspace.scenes[0]
        .document
        .live_scene_mut()
        .expect("scene")
        .meshes_mut()[1]
        .visible = false;
    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&ctx);
    assert_eq!(
        app.workspace.scenes[0].tools.contacts.status(),
        Some(ContactStatus::AntagonistUnusable),
        "hiding the other scan explains why nothing is measured"
    );

    app.workspace.scenes[0]
        .document
        .live_scene_mut()
        .expect("scene")
        .meshes_mut()[1]
        .visible = true;
    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&ctx);
    assert!(
        !matches!(
            app.workspace.scenes[0].tools.contacts.status(),
            Some(ContactStatus::AntagonistUnusable)
        ),
        "the sentence must not outlive the reason for it"
    );
    assert!(
        !app.workspace.scenes[0].tools.contacts.has_status_override(),
        "and the override must be gone, not merely overwritten"
    );
}

#[test]
fn a_dropped_answer_releases_the_request_so_the_scene_can_be_measured_again() {
    let mut app = test_app("contact-dropped-answer-resubmits");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let request = pending(&app);
    let keys = request.keys;

    app.workspace.scenes[0]
        .document
        .live_scene_mut()
        .expect("scene")
        .meshes_mut()[0]
        .transform = Affine3A::from_translation(Vec3::new(0.0, 0.0, 2.0));
    app.workspace.scenes[0].tools.contacts.hold_for_drag();
    deliver_answer(&app, request, ContactFailure::NoSurface);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    assert!(
        app.workspace.scenes[0]
            .tools
            .contacts
            .pending_request()
            .is_none(),
        "a dropped answer must release the request it belonged to"
    );

    app.workspace.scenes[0]
        .document
        .live_scene_mut()
        .expect("scene")
        .meshes_mut()[0]
        .transform = Affine3A::IDENTITY;
    app.workspace.scenes[0].tools.contacts.resume_after_drag();
    assert!(
        app.workspace.scenes[0]
            .tools
            .contacts
            .needs_measurement(keys),
        "with the drag over, the dropped answer must not be treated as still \
         pending: nothing is running and nothing would ever submit one"
    );
    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&ctx);

    let resubmitted = pending(&app);
    assert_eq!(
        resubmitted.keys, keys,
        "the scene is back to the keys the answer described, so those are what \
         the reading asks for"
    );
    assert_ne!(
        resubmitted.request_id, request.request_id,
        "and it is a new measurement, not the request whose answer was dropped"
    );
}

#[test]
fn a_matching_measurement_completed_during_a_drag_is_dropped_and_retried() {
    let mut app = test_app("contact-held-answer-resubmits");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let request = pending(&app);
    let keys = request.keys;

    app.workspace.scenes[0].tools.contacts.hold_for_drag();
    deliver_measured_answer(&app, request);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    let state = &app.workspace.scenes[0].tools.contacts;
    assert!(
        state.fields().is_empty(),
        "held fields must stay off the scans"
    );
    assert!(state.measured_keys().is_none());
    assert!(
        state.pending_request().is_none(),
        "the rejected answer must release its in-flight request"
    );
    assert_eq!(
        state.status(),
        Some(ContactStatus::Remeasuring),
        "a rejected reading keeps the drag explanation"
    );
    assert!(
        !state.needs_measurement(keys),
        "a held pair must not submit another measurement during the drag"
    );

    app.workspace.scenes[0].tools.contacts.resume_after_drag();
    assert!(
        app.workspace.scenes[0]
            .tools
            .contacts
            .needs_measurement(keys)
    );
    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&ctx);
    let retry = pending(&app);
    assert_eq!(retry.keys, keys);
    assert_ne!(retry.request_id, request.request_id);
}
