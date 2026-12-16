//! Contact readings at application level: worker answers, scene sync, the
//! Escape order, and popover wiring.

#![allow(clippy::expect_used, clippy::float_cmp)]

use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use glam::{Affine3A, Vec3};
use occluview_contact::{ContactDiagnostics, ContactStats};
use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId, Vertex};
use occluview_render::ContactFieldTexels;

use super::bar::occupied_contact_bar_rect;
use super::details::occupied_contact_details_rect;
use crate::align::state::{AlignDrag, AlignOverlay};
use crate::app::OccluViewApp;
use crate::app::app_test_support::test_app;
use crate::app::workspace::id::SceneKey;
use crate::contact::state::{ContactLayerField, ContactRequest, ContactStatus};
use crate::contact::worker::{ContactCompletion, ContactFailure, ContactOutcome, ContactWorker};
use crate::i18n::message_id;
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use crate::layers_overlay::LayerOverlayChanges;
use crate::viewer::home_camera_for_scene;

pub(super) fn triangle(x: f32, z: f32) -> Mesh {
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

pub(super) fn open_contacts_on(app: &mut OccluViewApp, layer: SceneMeshId) -> bool {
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
        request_id: request.request_id,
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
        request_id: request.request_id,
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

#[test]
fn opening_a_reading_clears_the_align_heatmap() {
    let mut app = test_app("contact-clears-align-heatmap");
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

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

    // Use the menu's own copy: a second Arc handle would trip
    // live_scene_mut's sole-owner assertion.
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

#[test]
fn opening_contacts_from_the_menu_does_not_edit_the_scene_under_a_second_handle() {
    let (scene, first, _second, _third) = three_layer_scene();
    let mut app = test_app("contacts-menu-heatmap-up");
    // Install the scene as the sole handle so the setup's in-place edits are legal.
    let vertex_count = scene.meshes()[0].mesh.vertices().len();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    app.workspace.scenes[0].tools.align.overlay = AlignOverlay::Map;
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(first, vec![[1, 2, 3, 4]; vertex_count], AlignOverlay::Map),
        "fixture: the heatmap has colours to clear"
    );
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .clone();
    let scene_ptr = Arc::as_ptr(&scene);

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
    assert_eq!(
        Arc::as_ptr(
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

#[test]
fn the_shader_is_told_the_width_the_field_was_packed_with() {
    let mut app = test_app("contact-field-width-wiring");
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let request = pending(&app);

    // A 7-texel-wide packed field, chosen to differ from `CONTACT_FIELD_TEXTURE_WIDTH`.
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
    // `prepared_scene_updates` walks in layer order, and the subject is the first layer.
    let subject_update = updates.first().expect("the scene has layers");
    assert_eq!(
        subject_update.uniform.contact_field_width, 7.0,
        "the shader must be told the row length the field was packed with, \
         not the 1024 ceiling"
    );
}

fn press_escape(app: &mut OccluViewApp) {
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    ctx.run_ui(raw, |_ui| {
        app.active_context()
            .expect("live test scene")
            .handle_contact_escape(&ctx);
    })
    .drop_without_applying_deltas();
}

#[test]
fn escape_closes_the_details_popover_before_the_reading() {
    let mut app = test_app("contact-escape-order");
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    open_contacts_on(&mut app, first);
    app.workspace.scenes[0].tools.contacts.toggle_details();
    assert!(
        app.workspace.scenes[0].tools.contacts.details_open(),
        "fixture: the popover is open"
    );

    press_escape(&mut app);
    assert!(
        !app.workspace.scenes[0].tools.contacts.details_open(),
        "the popover goes first"
    );
    assert!(
        app.workspace.scenes[0].tools.contacts.is_open(),
        "the first Escape closes only the popover"
    );

    press_escape(&mut app);
    assert!(
        !app.workspace.scenes[0].tools.contacts.is_open(),
        "the second Escape closes the reading"
    );
}

/// A square in the x-y plane at depth `z`, two triangles.
fn square(z: f32) -> Mesh {
    Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, z)),
            Vertex::at(Vec3::new(4.0, 0.0, z)),
            Vertex::at(Vec3::new(4.0, 4.0, z)),
            Vertex::at(Vec3::new(0.0, 4.0, z)),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
    .expect("a square is a mesh")
}

fn gap_readouts(output: &egui::FullOutput) -> usize {
    output
        .shapes
        .iter()
        .filter(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().contains('−'))
        })
        .count()
}

#[test]
fn hovering_the_reading_panels_paints_no_field_readout() {
    let mut app = test_app("contact-hover-panels");
    let mut scene = Scene::new();
    let subject = scene.add(SceneMesh::new(square(0.0)));
    let subject_id = scene.meshes()[subject].id();
    // The antagonist lies behind, so the subject's nearest surface is a gap.
    scene.add(SceneMesh::new(square(-0.4)));
    let mut camera = home_camera_for_scene(&scene);
    // The pair fills the viewport, so both panels cover measured triangles.
    camera.zoom_by(0.3);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].render.camera = Some(camera);

    assert!(open_contacts_on(&mut app, subject_id));
    app.workspace.scenes[0].tools.contacts.toggle_details();
    let request = pending(&app);
    let worker = app.workspace.scenes[0]
        .tools
        .contacts
        .worker()
        .expect("a worker");
    worker.publish_for_tests(ContactCompletion {
        generation: worker.generation(),
        request_id: request.request_id,
        keys: request.keys,
        outcome: ContactOutcome::Measured {
            subject_signed_mm: vec![0.05; 4],
            antagonist_signed_mm: vec![0.05; 4],
            stats: ContactStats::default(),
            diagnostics: ContactDiagnostics {
                subject_verts: 4,
                antagonist_verts: 4,
                subject_measured: 4,
                antagonist_measured: 4,
                ..ContactDiagnostics::default()
            },
        },
    });
    let repaint_ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&repaint_ctx);
    assert!(
        !app.workspace.scenes[0].tools.contacts.fields().is_empty(),
        "fixture: the reading is painted before the pointer is placed"
    );

    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 800.0));
    let ctx = egui::Context::default();
    let mut frame = |pointer: Option<egui::Pos2>| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events: pointer.map(egui::Event::PointerMoved).into_iter().collect(),
                ..Default::default()
            },
            |ui| {
                let response = ui.allocate_response(ui.available_size(), egui::Sense::hover());
                let mut scene = app.active_context().expect("live test scene");
                let _ = scene.show_contact_bar(ui, response.rect, &ctx);
                scene.show_contact_hover(ui, &response, &ctx);
            },
        )
    };
    frame(None).drop_without_applying_deltas();
    let scene_key = SceneKey::INITIAL;
    let bar = occupied_contact_bar_rect(&ctx, scene_key).expect("the strip publishes its rect");
    let details =
        occupied_contact_details_rect(&ctx, scene_key).expect("the popover publishes its rect");

    let over_strip = frame(Some(bar.center()));
    assert_eq!(
        gap_readouts(&over_strip),
        0,
        "the strip covers the pointer; no readout may name a hidden value"
    );
    over_strip.drop_without_applying_deltas();

    let over_details = frame(Some(details.center()));
    assert_eq!(
        gap_readouts(&over_details),
        0,
        "the details popover covers the pointer; no readout may name a hidden value"
    );
    over_details.drop_without_applying_deltas();

    let exposed = frame(Some(egui::pos2(
        viewport.center().x - 300.0,
        viewport.center().y,
    )));
    assert_eq!(
        gap_readouts(&exposed),
        1,
        "control: away from both panels the pointer names its measured value once"
    );
    exposed.drop_without_applying_deltas();
}

#[test]
fn escape_leaves_the_reading_open_while_a_bridge_split_is_active() {
    let mut app = test_app("contact-escape-bridge-split");
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    app.active_context()
        .expect("live test scene")
        .begin_bridge_split_from_layer(&scene, first);
    assert!(
        app.workspace.scenes[0].tools.bridge_split_active(),
        "fixture: the split owns the keyboard"
    );

    press_escape(&mut app);
    assert!(
        app.workspace.scenes[0].tools.contacts.is_open(),
        "a split that owns Escape must not close the reading"
    );
}

#[test]
fn hiding_the_only_antagonist_names_the_antagonist() {
    let mut app = test_app("contact-hidden-only-antagonist");
    let ctx = app.ui.repaint_ctx.clone();
    let mut scene = Scene::new();
    let subject_index = scene.add(SceneMesh::new(triangle(0.0, 0.0)));
    let antagonist_index = scene.add(SceneMesh::new(triangle(0.0, 0.1)));
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let subject = ids[subject_index];
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    assert!(open_contacts_on(&mut app, subject));
    assert!(wait_for_contact_worker(&app, Duration::from_secs(10)));
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);
    app.workspace.scenes[0]
        .document
        .live_scene_mut()
        .expect("scene")
        .meshes_mut()[antagonist_index]
        .visible = false;
    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&ctx);
    assert_eq!(
        app.workspace.scenes[0].tools.contacts.status(),
        Some(ContactStatus::AntagonistUnusable),
        "hiding the only other surface must name the antagonist, not the subject"
    );
}

#[test]
fn moving_a_measured_scan_clears_the_map_and_keeps_the_remeasuring_status() {
    let mut app = test_app("contact-moved-remeasuring");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let request = pending(&app);
    deliver_measured_answer(&app, request);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);
    assert!(!app.workspace.scenes[0].tools.contacts.fields().is_empty());

    app.workspace.scenes[0]
        .document
        .live_scene_mut()
        .expect("scene")
        .meshes_mut()[0]
        .transform = Affine3A::from_translation(Vec3::new(0.0, 0.0, 2.0));
    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&ctx);

    let contacts = &app.workspace.scenes[0].tools.contacts;
    assert!(
        contacts.fields().is_empty(),
        "the map measured before the move must come down"
    );
    assert_eq!(
        contacts.status(),
        Some(ContactStatus::Remeasuring),
        "a moved scan is re-measured, not measured for the first time"
    );
    let retry = contacts
        .pending_request()
        .expect("a replacement measurement is in flight");
    assert_ne!(retry.request_id, request.request_id);
}

#[test]
fn opening_another_measured_reading_repaints_the_viewport() {
    let mut app = test_app("contact-open-repaint");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let request = pending(&app);
    deliver_measured_answer(&app, request);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);
    assert!(!app.workspace.scenes[0].tools.contacts.fields().is_empty());
    app.workspace.scenes[0].render.invalidation.reset();

    assert!(open_contacts_on(&mut app, second));
    assert!(
        app.workspace.scenes[0].tools.contacts.fields().is_empty(),
        "the previous reading's colours are dropped"
    );
    assert!(
        app.workspace.scenes[0]
            .render
            .invalidation
            .live_scene_stale(),
        "dropping the previous contact colours must invalidate the live scene"
    );
}

#[test]
fn holding_a_reading_for_a_hand_drag_repaints_the_viewport() {
    let mut app = test_app("contact-hold-repaint");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let request = pending(&app);
    deliver_measured_answer(&app, request);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);
    assert!(!app.workspace.scenes[0].tools.contacts.fields().is_empty());
    app.workspace.scenes[0].render.invalidation.reset();
    app.workspace.scenes[0].tools.align.drag = Some(AlignDrag {
        layer: first,
        start: Affine3A::IDENTITY,
        grab_local: Vec3::ZERO,
    });

    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&ctx);

    let contacts = &app.workspace.scenes[0].tools.contacts;
    assert!(contacts.fields().is_empty());
    assert_eq!(contacts.status(), Some(ContactStatus::Remeasuring));
    assert!(
        app.workspace.scenes[0]
            .render
            .invalidation
            .live_scene_stale(),
        "taking the held map down must invalidate the live scene"
    );
}

fn hover_readout_texts(
    name: &str,
    subject_z: f32,
    antagonist_z: f32,
    subject_signed: f32,
    antagonist_signed: f32,
) -> (OccluViewApp, Vec<String>) {
    let mut app = test_app(name);
    let mut scene = Scene::new();
    let subject = scene.add(SceneMesh::new(square(subject_z)));
    let subject_id = scene.meshes()[subject].id();
    scene.add(SceneMesh::new(square(antagonist_z)));
    let mut camera = home_camera_for_scene(&scene);
    camera.zoom_by(0.3);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].render.camera = Some(camera);

    assert!(open_contacts_on(&mut app, subject_id));
    let request = pending(&app);
    let worker = app.workspace.scenes[0]
        .tools
        .contacts
        .worker()
        .expect("a worker");
    worker.publish_for_tests(ContactCompletion {
        generation: worker.generation(),
        request_id: request.request_id,
        keys: request.keys,
        outcome: ContactOutcome::Measured {
            subject_signed_mm: vec![subject_signed; 4],
            antagonist_signed_mm: vec![antagonist_signed; 4],
            stats: ContactStats::default(),
            diagnostics: ContactDiagnostics {
                subject_verts: 4,
                antagonist_verts: 4,
                subject_measured: 4,
                antagonist_measured: 4,
                ..ContactDiagnostics::default()
            },
        },
    });
    let repaint_ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&repaint_ctx);
    assert!(
        !app.workspace.scenes[0].tools.contacts.fields().is_empty(),
        "the reading is painted before the pointer is placed"
    );

    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 800.0));
    let ctx = egui::Context::default();
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerMoved(viewport.center())],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_response(ui.available_size(), egui::Sense::hover());
            let mut scene = app.active_context().expect("live test scene");
            scene.show_contact_hover(ui, &response, &ctx);
        },
    );
    let texts = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    output.drop_without_applying_deltas();
    (app, texts)
}

#[test]
fn hovering_an_occluded_subject_reads_the_nearer_antagonist() {
    let (app, texts) = hover_readout_texts("contact-hover-nearest", -0.4, 0.0, -0.05, 0.05);
    let gap = app.ui.locale.tr(message_id!("contact-readout-gap"));
    let depth = app.ui.locale.tr(message_id!("contact-readout-load"));
    assert!(
        texts.iter().any(|text| text.contains(&gap)),
        "the pointer is over the antagonist's visible surface: {texts:?}"
    );
    assert!(
        texts.iter().all(|text| !text.contains(&depth)),
        "the hidden subject's reading must not be shown: {texts:?}"
    );
}

#[test]
fn an_unmeasured_near_surface_hides_the_reading_behind_it() {
    let (app, texts) = hover_readout_texts(
        "contact-hover-unmeasured-near",
        0.0,
        -0.4,
        f32::INFINITY,
        0.05,
    );
    let gap = app.ui.locale.tr(message_id!("contact-readout-gap"));
    let depth = app.ui.locale.tr(message_id!("contact-readout-load"));
    assert!(
        texts
            .iter()
            .all(|text| !text.contains(&gap) && !text.contains(&depth)),
        "a nearer surface without a reading must not expose the one behind it: {texts:?}"
    );
}

#[test]
fn removing_a_pair_layer_cancels_the_running_reading() {
    let mut app = test_app("contact-missing-layer-cancels");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let before = app.workspace.scenes[0]
        .tools
        .contacts
        .worker()
        .expect("worker")
        .generation();
    let mut scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    let index = scene
        .meshes()
        .iter()
        .position(|entry| entry.id() == first)
        .expect("subject layer");
    scene.remove(index);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].render.invalidation.reset();

    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&ctx);

    assert!(
        !app.workspace.scenes[0].tools.contacts.is_open(),
        "the reading closes when one of its layers leaves the scene"
    );
    assert!(
        app.workspace.scenes[0]
            .tools
            .contacts
            .worker()
            .is_some_and(|worker| worker.generation() > before),
        "the dropped reading's worker job must be cancelled"
    );
    assert!(
        app.workspace.scenes[0]
            .render
            .invalidation
            .live_scene_stale(),
        "the remaining layer must repaint without the dropped colours"
    );
}
