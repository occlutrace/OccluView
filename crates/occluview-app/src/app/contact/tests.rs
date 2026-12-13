#![allow(clippy::expect_used, clippy::float_cmp, clippy::unwrap_used)]

use super::super::*;
use super::bar::contact_bar_rect;
use crate::app::align::display::AlignOverlay;
use crate::app::app_test_support::test_app;
use crate::contact::worker::{
    ContactCompletion, ContactFailure, ContactOutcome, ContactWorker,
};
use crate::contact::state::{ContactLayerField, ContactRequest, ContactStatus};
use glam::Vec3;
use occluview_contact::{ContactDiagnostics, ContactStats};
use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId, Vertex};
use occluview_render::ContactFieldTexels;
use std::sync::Arc;
use std::time::Duration;

fn triangle(x: f32, z: f32) -> Mesh {
    Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(x, 0.0, z)),
            Vertex::at(Vec3::new(x + 1.0, 0.0, z)),
            Vertex::at(Vec3::new(x, 1.0, z)),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle is a mesh")
}

fn three_layer_scene() -> (Scene, SceneMeshId, SceneMeshId, SceneMeshId) {
    let mut scene = Scene::new();
    let first = scene.add(SceneMesh::new(triangle(0.0, 0.0)));
    let second = scene.add(SceneMesh::new(triangle(0.0, 0.1)));
    let third = scene.add(SceneMesh::new(triangle(0.0, 5.0)));
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    (scene, ids[first], ids[second], ids[third])
}

fn open_contacts_on(app: &mut OccluViewApp, layer: SceneMeshId) -> bool {
    app.workspace.scenes[0].tools.align.settings.show_deviation = false;
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    app.active_context()
        .expect("live test scene")
        .begin_contacts_from_layer(&scene, layer)
}

fn pending(app: &OccluViewApp) -> ContactRequest {
    app.workspace.scenes[0]
        .tools
        .contacts
        .pending_request()
        .expect("a submitted reading waits for its answer")
}

fn wait_for_contact_worker(app: &OccluViewApp, timeout: Duration) -> bool {
    app.workspace.scenes[0]
        .tools
        .contacts
        .worker()
        .is_some_and(|worker| worker.wait_for_output(timeout))
}

fn deliver_answer(app: &OccluViewApp, request: ContactRequest, failure: ContactFailure) {
    let worker = app.workspace.scenes[0]
        .tools
        .contacts
        .worker()
        .expect("a worker");
    worker.publish_for_tests(ContactCompletion {
        generation: worker.generation(),
        request_id: request.id,
        keys: request.keys,
        outcome: ContactOutcome::Failed(failure),
    });
}

fn deliver_measured_answer(app: &OccluViewApp, request: ContactRequest) {
    let worker = app.workspace.scenes[0]
        .tools
        .contacts
        .worker()
        .expect("a worker");
    worker.publish_for_tests(ContactCompletion {
        generation: worker.generation(),
        request_id: request.id,
        keys: request.keys,
        outcome: ContactOutcome::Measured {
            subject_signed_mm: vec![-0.05; 3],
            antagonist_signed_mm: vec![0.05; 3],
            stats: ContactStats::default(),
            diagnostics: ContactDiagnostics {
                subject_verts: 3,
                antagonist_verts: 3,
                subject_measured: 3,
                antagonist_measured: 3,
                ..ContactDiagnostics::default()
            },
        },
    });
}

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
    assert_ne!(superseded.id, current.id, "asking again is a new request");
    assert_ne!(superseded.keys, current.keys, "about different surfaces");

    deliver_answer(&app, superseded, ContactFailure::NoSurface);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.contacts.status(),
        Some(crate::contact::state::ContactStatus::Measuring),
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
            .map(|request| request.id),
        Some(current.id),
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
        .transform = glam::Affine3A::from_translation(Vec3::new(0.0, 0.0, 2.0));
    app.workspace.scenes[0].tools.contacts.hold_for_drag();
    assert!(
        app.workspace.scenes[0].tools.contacts.fields().is_empty(),
        "the hold clears them"
    );

    deliver_answer(&app, request, ContactFailure::NoSurface);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.contacts.status(),
        Some(crate::contact::state::ContactStatus::Remeasuring),
        "the reading is still held, and an answer from before the move must not \
         replace what the panel is saying"
    );
    assert!(
        !app.workspace.scenes[0].tools.contacts.refused(),
        "nor leave a refusal behind for a pose the operator has already left"
    );
    assert!(app.workspace.scenes[0].tools.contacts.fields().is_empty());
}

/// A failed spawn is not kept, so the next reading gets a working thread.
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
        Some(crate::contact::state::ContactStatus::Failed(
            ContactFailure::WorkerFailed
        )),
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

/// Retry must reach a fresh worker, not re-report the failure that stopped it.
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

/// The unusable sentence must clear when the hidden scan returns.
#[test]
fn showing_a_scan_again_clears_the_unusable_sentence() {
    let mut app = test_app("contact-unusable-clears");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    assert!(
        wait_for_contact_worker(&app, Duration::from_secs(10)),
        "the contact worker reports output or failure"
    );
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    // Hide the antagonist: the reading cannot be measured right now.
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
        Some(crate::contact::state::ContactStatus::AntagonistUnusable),
        "hiding the other scan explains why nothing is measured"
    );

    // Show it again: the override should clear.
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
            Some(crate::contact::state::ContactStatus::AntagonistUnusable)
        ),
        "the sentence must not outlive the reason for it"
    );
    assert!(
        !app.workspace.scenes[0]
            .tools
            .contacts
            .has_unusable_override(),
        "and the override must be gone, not merely overwritten"
    );
    let _ = second;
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
        .transform = glam::Affine3A::from_translation(Vec3::new(0.0, 0.0, 2.0));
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
        .transform = glam::Affine3A::IDENTITY;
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
        resubmitted.id, request.id,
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

    // The live keys still describe the original pose.
    app.workspace.scenes[0].tools.contacts.hold_for_drag();
    deliver_measured_answer(&app, request);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);

    let state = &app.workspace.scenes[0].tools.contacts;
    assert!(state.fields().is_empty(), "held fields must stay off the scans");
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
    assert!(app.workspace.scenes[0].tools.contacts.needs_measurement(keys));
    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&ctx);
    let retry = pending(&app);
    assert_eq!(retry.keys, keys);
    assert_ne!(retry.id, request.id);
}

/// A failed Align worker is replaced, not latched.
#[test]
fn the_align_worker_is_replaced_after_it_dies() {
    let mut app = test_app("align-worker-respawn");
    assert!(!app
        .active_context()
        .expect("live test scene")
        .align_worker_mut()
        .has_failed());

    app.active_context()
        .expect("live test scene")
        .align_worker_mut()
        .poison_queue_for_tests();
    assert!(
        app.workspace.scenes[0]
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(crate::align::align_worker::AlignWorker::has_failed),
        "the worker must actually be marked failed, or this test proves nothing"
    );

    assert!(
        !app.active_context()
            .expect("live test scene")
            .align_worker_mut()
            .has_failed(),
        "asking for the worker again must hand back a live one"
    );
}

/// A layer wears one measured map at a time, so opening a reading takes the
/// Align heatmap down.
#[test]
fn opening_a_reading_clears_the_align_heatmap() {
    use crate::app::align::display::AlignOverlay;

    let mut app = test_app("contact-clears-align-heatmap");
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    // The state a landed Best fit leaves behind: a map up on the moving scan.
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(first, vec![[12, 34, 56, 255]; 3], AlignOverlay::Map),
        "the map attaches to a layer whose vertex count it matches"
    );
    assert!(
        app.active_context()
            .expect("live test scene")
            .align_overlay_is_up(),
        "the map is up before the reading opens, or this proves nothing"
    );

    // Use the menu's own copy: a second Arc handle would trip live_scene_mut's sole-owner assertion.
    let draft = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    assert!(
        app.active_context()
            .expect("live test scene")
            .begin_contacts_from_layer(&draft, first),
        "the reading opens on the nearest eligible antagonist"
    );

    assert!(
        !app.workspace.scenes[0].tools.align.settings.show_deviation,
        "the heatmap toggle must not keep claiming a map is visible"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing,
        "the overlay must say it is gone, not still be a map"
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .align_overlay_is_up(),
        "the map's colour arrays must be dropped, not only the flag"
    );
    assert!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()
            .iter()
            .all(|entry| entry.overlay_colors().is_none()),
        "no layer may still carry the align map's colours under the reading"
    );
}

/// Opening contacts from the menu must not copy the scene out from under the menu's Arc handle.
#[test]
fn opening_contacts_from_the_menu_does_not_edit_the_scene_under_a_second_handle() {
    let (scene, first, _second, _third) = three_layer_scene();
    let mut app = test_app("contacts-menu-heatmap-up");
    // Install the scene as the sole handle so the setup's in-place edits are legal.
    let vertex_count = scene.meshes()[0].mesh.vertices().len();
    app.workspace.scenes[0].document.scene = Some(std::sync::Arc::new(scene));
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    app.workspace.scenes[0].tools.align.overlay = AlignOverlay::Map;
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(first, vec![[1, 2, 3, 4]; vertex_count], AlignOverlay::Map),
        "fixture: the heatmap has colours to clear"
    );
    // One clone, as the menus take, then move it into the dispatcher.
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .clone();
    let scene_ptr = std::sync::Arc::as_ptr(&scene);

    // The menu's request, through the real dispatcher, with the menu's own
    // scene handle still alive as `show_layers_overlay` holds it.
    let index = 0usize;
    let layer_id = first;
    let request = LayerContextRequest {
        index,
        layer_id,
        action: LayerContextAction::Contacts,
    };
    let ctx = egui::Context::default();
    app.active_context()
        .expect("live test scene")
        .apply_layer_overlay_changes(
            scene,
            &[],
            LayerOverlayChanges {
                context_request: Some(request),
                layer_edits: Vec::new(),
                ..Default::default()
            },
            &ctx,
        );

    assert!(
        app.workspace.scenes[0].tools.contacts.is_open(),
        "the reading the operator asked for opens"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing,
        "and the heatmap gives way to it, which is the in-place edit under test"
    );
    // The second handle must still be looking at the same scene, i.e. nothing
    // copied it out from under the caller.
    assert_eq!(
        std::sync::Arc::as_ptr(
            app.workspace.scenes[0]
                .document
                .scene
                .as_ref()
                .expect("scene")
        ),
        scene_ptr,
        "the document must still hold the very scene the caller passed, not a copy"
    );
}

/// The uniform must carry the field's real row length, not the 1024 ceiling.
#[test]
fn the_shader_is_told_the_width_the_field_was_packed_with() {
    let mut app = test_app("contact-field-width-wiring");
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let request = pending(&app);

    // A 7-texel-wide packed field, chosen to differ from the 1024 ceiling.
    let texels =
        Arc::new(ContactFieldTexels::new(vec![0u8; 7 * 4], 7, 1).expect("a 7x1 packed field"));
    let subject_field = ContactLayerField {
        layer: request.pair.subject,
        signed_mm: Arc::new(vec![0.0; 3]),
        texels: Arc::clone(&texels),
        revision: 1,
    };
    let antagonist_field = ContactLayerField {
        layer: request.pair.antagonist,
        signed_mm: Arc::new(vec![0.0; 3]),
        texels: Arc::new(ContactFieldTexels::new(vec![0u8; 4], 1, 1).expect("a 1x1 field")),
        revision: 2,
    };
    assert!(
        app.workspace.scenes[0].tools.contacts.store_measured(
            request,
            subject_field,
            antagonist_field,
            ContactStats::default(),
        ),
        "the reading must be accepted before it can be painted"
    );

    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let updates = app
        .active_context()
        .expect("live test scene")
        .prepared_scene_updates(&scene);
    // `prepared_scene_updates` walks the scene in layer order, and the subject
    // is the first layer of `three_layer_scene`.
    let subject_update = updates.first().expect("the scene has layers");
    assert_eq!(
        subject_update.uniform.contact_field_width, 7.0,
        "the shader must be told the row length the field was packed with, \
         not the 1024 ceiling"
    );
}


    #[test]
    fn contact_bar_stays_clear_of_layers_and_inside_the_viewport() {
        for width in [600.0, 1024.0, 1600.0] {
            let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 768.0));
            let layers = crate::layers_overlay::layer_overlay_rect(viewport, 4);
            let bar = contact_bar_rect(viewport, 4);
            assert!(
                viewport.contains_rect(bar),
                "bar outside {width}px viewport: {bar:?}"
            );
            assert!(
                !layers.intersects(bar),
                "bar overlaps layers at {width}px: {bar:?}"
            );
        }
    }
