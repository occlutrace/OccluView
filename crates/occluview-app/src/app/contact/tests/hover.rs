//! Contact hover readout tests: panel occlusion and nearest-surface readings.

use std::sync::Arc;

use eframe::egui;
use glam::Vec3;

use occluview_contact::{ContactDiagnostics, ContactStats};
use occluview_core::{Mesh, Scene, SceneMesh, Vertex};

use crate::app::app_test_support::test_app;
use crate::app::workspace::id::SceneKey;
use crate::contact::worker::ContactCompletion;
use crate::contact::worker::ContactOutcome;
use crate::i18n::message_id;
use crate::viewer::home_camera_for_scene;

use super::super::bar::occupied_contact_bar_rect;
use super::super::details::occupied_contact_details_rect;
use super::{open_contacts_on, pending};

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
    subject_z: f32,
    antagonist_z: f32,
    subject_signed: f32,
    antagonist_signed: f32,
) -> (crate::app::OccluViewApp, Vec<String>) {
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
