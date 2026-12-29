//! Contact hover readout tests: panel occlusion and nearest-surface readings.

use std::sync::Arc;

use eframe::egui;
use glam::Vec3;

use occluview_contact::{ContactDiagnostics, ContactStats};
use occluview_core::{Mesh, Scene, SceneMesh, Vertex};

use crate::app::OccluViewApp;
use crate::app::state_tool::ContactProbe;
use crate::app::test_support::{key_event, test_app};
use crate::app::workspace::id::SceneKey;
use crate::contact::state::ContactStatus;
use crate::contact::worker::ContactCompletion;
use crate::contact::worker::ContactOutcome;
use crate::i18n::message_id;
use crate::viewer::home_camera_for_scene;

use super::super::bar::occupied_contact_bar_rect;
use super::super::details::occupied_contact_details_rect;
use super::{deliver_measured_answer, open_contacts_on, pending};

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

fn assert_contact_panel_hover_readouts(
    viewport: egui::Rect,
    bar: egui::Rect,
    details: egui::Rect,
    mut frame: impl FnMut(Option<egui::Pos2>) -> egui::FullOutput,
) {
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

    assert_contact_panel_hover_readouts(viewport, bar, details, frame);
}

fn hover_readout_texts(
    name: &str,
    layers: &[f32],
    subject_signed: f32,
    antagonist_signed: f32,
) -> (OccluViewApp, Vec<String>) {
    let mut app = test_app(name);
    let mut scene = Scene::new();
    let subject = scene.add(SceneMesh::new(square(layers[0])));
    let subject_id = scene.meshes()[subject].id();
    for z in &layers[1..] {
        scene.add(SceneMesh::new(square(*z)));
    }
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
    let (app, texts) = hover_readout_texts("contact-hover-nearest", &[-0.4, 0.0], -0.05, 0.05);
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
        &[0.0, -0.4],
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
fn an_opaque_layer_in_front_of_the_pair_hides_the_hover_reading() {
    // The third square is nearest the camera: what the pointer is on is not part of the pair.
    let (app, texts) =
        hover_readout_texts("contact-hover-front-layer", &[-0.4, 0.0, 0.4], -0.05, 0.05);
    let gap = app.ui.locale.tr(message_id!("contact-readout-gap"));
    let depth = app.ui.locale.tr(message_id!("contact-readout-load"));
    assert!(
        texts
            .iter()
            .all(|text| !text.contains(&gap) && !text.contains(&depth)),
        "a reading behind an opaque layer must not be shown: {texts:?}"
    );
}

fn probe_paint_texts(app: &mut OccluViewApp, viewport: egui::Rect) -> Vec<String> {
    let ctx = egui::Context::default();
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_response(ui.available_size(), egui::Sense::hover());
            let scene = app.active_context().expect("live test scene");
            scene.show_contact_probe(ui, response.rect);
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
    texts
}

#[test]
fn a_hidden_layer_does_not_paint_the_pinned_readout() {
    let mut app = test_app("contact-pinned-hidden-layer");
    let mut scene = Scene::new();
    let subject_index = scene.add(SceneMesh::new(square(0.0)));
    let subject_id = scene.meshes()[subject_index].id();
    scene.add(SceneMesh::new(square(-0.4)));
    let mut camera = home_camera_for_scene(&scene);
    camera.zoom_by(0.3);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].render.camera = Some(camera);

    assert!(open_contacts_on(&mut app, subject_id));
    let request = pending(&app);
    deliver_measured_answer(&app, request);
    let repaint_ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .drain_contacts_worker(&repaint_ctx);
    let revision = app.workspace.scenes[0]
        .tools
        .contacts
        .field_for(subject_id)
        .expect("the subject has a measured field")
        .revision;
    app.workspace.scenes[0].tools.contact_probe = Some(ContactProbe {
        layer: subject_id,
        revision,
        triangle_index: 0,
        point: Vec3::new(8.0 / 3.0, 4.0 / 3.0, 0.0),
    });

    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 800.0));
    let depth = app.ui.locale.tr(message_id!("contact-readout-load"));
    let gap = app.ui.locale.tr(message_id!("contact-readout-gap"));
    let pinned = probe_paint_texts(&mut app, viewport);
    assert!(
        pinned.iter().any(|text| text.contains(&depth)),
        "fixture: the pinned point lies in the measured subject: {pinned:?}"
    );

    app.workspace.scenes[0]
        .document
        .live_scene_mut()
        .expect("scene")
        .meshes_mut()[subject_index]
        .visible = false;
    app.active_context()
        .expect("live test scene")
        .sync_contacts_with_scene(&repaint_ctx);
    assert_eq!(
        app.workspace.scenes[0].tools.contacts.status(),
        Some(ContactStatus::SubjectUnusable),
        "fixture: hiding the subject makes the reading unusable"
    );

    let after_hide = probe_paint_texts(&mut app, viewport);
    assert!(
        after_hide
            .iter()
            .all(|text| !text.contains(&depth) && !text.contains(&gap)),
        "a hidden layer is not drawn, so its pinned depth readout must not paint: {after_hide:?}"
    );
}

pub(super) fn keyboard_probe_app() -> OccluViewApp {
    let mut app = test_app("contact-keyboard-probe");
    let mut scene = Scene::new();
    let subject = scene.add(SceneMesh::new(square(0.0)));
    let subject_id = scene.meshes()[subject].id();
    scene.add(SceneMesh::new(square(-0.4)));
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
            subject_signed_mm: vec![-0.05; 4],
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
    app
}

#[test]
fn keyboard_probe_pins_a_point_and_exposes_the_readout() {
    let mut app = keyboard_probe_app();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 800.0));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![key_event(egui::Key::ArrowRight), key_event(egui::Key::P)],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_response(ui.available_size(), egui::Sense::hover());
            let mut scene = app.active_context().expect("live test scene");
            scene.handle_contact_probe_key(&ctx, response.rect);
            scene.show_contact_probe(ui, response.rect);
        },
    );
    assert!(
        app.workspace.scenes[0].tools.contact_probe.is_some(),
        "P without a pointer pins a keyboard point"
    );
    let cursor = app.workspace.scenes[0]
        .tools
        .contact_probe_cursor
        .expect("the arrow key places the keyboard point");
    assert_ne!(
        cursor,
        viewport.center(),
        "the arrow key nudges the keyboard point"
    );
    let depth = app.ui.locale.tr(message_id!("contact-readout-load"));
    let micros = app.ui.locale.tr(message_id!("unit-um-suffix"));
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("egui builds an AccessKit tree");
    let has_readout = |text: &str| text.contains(&depth) && text.contains(&micros);
    assert!(
        update.nodes.iter().any(|(_, node)| {
            node.label().is_some_and(has_readout) || node.value().is_some_and(has_readout)
        }),
        "the pinned readout must be exposed to accessibility"
    );
    output.drop_without_applying_deltas();
}
