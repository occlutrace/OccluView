//! Contact reading tests: opening, clearing, field packing and repainting.

use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use glam::{Affine3A, Vec3};

use occluview_contact::ContactStats;
use occluview_core::{Scene, SceneMesh, SceneMeshId};
use occluview_render::ContactFieldTexels;

use crate::align::state::{AlignDrag, AlignOverlay};
use crate::app::test_support::test_app;
use crate::contact::state::{ContactLayerField, ContactStatus};
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use crate::layers_overlay::LayerOverlayChanges;

use super::{
    deliver_measured_answer, open_contacts_on, pending, three_layer_scene, triangle,
    wait_for_contact_worker,
};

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

#[test]
fn flatten_toggle_reports_remeasuring() {
    let mut app = test_app("contact-flatten-reports-remeasuring");
    let ctx = app.ui.repaint_ctx.clone();
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let request = pending(&app);
    deliver_measured_answer(&app, request);
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&ctx);
    assert!(
        !app.workspace.scenes[0].tools.contacts.fields().is_empty(),
        "fixture: the reading is painted before the patch rule changes"
    );

    app.active_context()
        .expect("live test scene")
        .set_contacts_flatten_patches(true);

    assert_eq!(
        app.workspace.scenes[0].tools.contacts.status(),
        Some(ContactStatus::Remeasuring),
        "dropping a measured field for a replacement reading must report re-measuring"
    );
}
