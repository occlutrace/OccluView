//! Localized contact readouts and the sign of a value that rounds to zero.

use std::sync::Arc;

use eframe::egui;
use glam::Vec3;

use occluview_contact::{ContactDiagnostics, ContactLengthUnit, ContactStats, rounds_to_zero};
use occluview_core::{Mesh, Scene, SceneMesh, Vertex};

use crate::app::OccluViewApp;
use crate::app::test_support::test_app;
use crate::contact::worker::{ContactCompletion, ContactOutcome};
use crate::i18n::preference::UiLanguagePreference;
use crate::settings::UnitDisplay;
use crate::viewer::home_camera_for_scene;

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

fn contact_app(
    name: &str,
    unit: UnitDisplay,
    subject_signed: f32,
    antagonist_signed: f32,
    deepest_mm: f64,
) -> OccluViewApp {
    let mut app = test_app(name);
    app.ui
        .locale
        .set_preference(UiLanguagePreference::Explicit("ru"));
    app.persistence.settings.unit_display = unit;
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
            subject_signed_mm: vec![subject_signed; 4],
            antagonist_signed_mm: vec![antagonist_signed; 4],
            stats: ContactStats {
                deepest_mm,
                ..ContactStats::default()
            },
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
        "the reading is painted before the readout is requested"
    );
    app
}

fn text_shapes(output: &egui::FullOutput) -> Vec<String> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

fn hover_texts(app: &mut OccluViewApp) -> Vec<String> {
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
    let texts = text_shapes(&output);
    output.drop_without_applying_deltas();
    texts
}

fn bar_texts(app: &mut OccluViewApp) -> Vec<String> {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 800.0));
    let ctx = egui::Context::default();
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_response(ui.available_size(), egui::Sense::hover());
            let mut scene = app.active_context().expect("live test scene");
            let _ = scene.show_contact_bar(ui, response.rect, &ctx);
        },
    );
    let texts = text_shapes(&output);
    output.drop_without_applying_deltas();
    texts
}

#[test]
fn contact_readouts_localize_and_drop_a_rounded_zero_sign() {
    let mut gap = contact_app(
        "contact-readout-ru-gap",
        UnitDisplay::Millimeters,
        1.25,
        1.25,
        1.25,
    );
    let hover = hover_texts(&mut gap);
    assert!(
        hover.iter().any(|text| text == "зазор −1,25 мм"),
        "the Russian gap readout is «зазор −1,25 мм» (label and unit from ru.ftl, comma \
         decimal): {hover:?}"
    );
    gap.workspace.scenes[0].tools.contacts.toggle_details();
    let details = bar_texts(&mut gap);
    assert!(
        details.iter().any(|text| text == "1,25 мм"),
        "the details deepest value outside the hover readout uses the same localized unit \
         and comma decimal: {details:?}"
    );

    let mut tiny_gap = contact_app(
        "contact-readout-ru-zero-mm",
        UnitDisplay::Millimeters,
        0.0001,
        0.0001,
        0.0,
    );
    let hover = hover_texts(&mut tiny_gap);
    assert!(
        hover.iter().any(|text| text == "зазор 0 мкм"),
        "0.0001 mm rounds to 0 µm, so the gap readout prints no minus sign: {hover:?}"
    );

    let mut tiny_depth = contact_app(
        "contact-readout-ru-zero-in",
        UnitDisplay::Inches,
        -0.0011,
        -0.0011,
        0.0,
    );
    let hover = hover_texts(&mut tiny_depth);
    assert!(
        hover.iter().any(|text| text == "глубина 0,0000 дюйм"),
        "-0.0011 mm rounds to 0.0000 in, so the depth readout prints no plus sign: {hover:?}"
    );

    assert!(
        rounds_to_zero(0.00049, ContactLengthUnit::Millimeters),
        "0.49 µm rounds to 0 µm"
    );
    assert!(
        !rounds_to_zero(0.00051, ContactLengthUnit::Millimeters),
        "0.51 µm rounds to 1 µm"
    );
    assert!(
        rounds_to_zero(0.0011, ContactLengthUnit::Inches),
        "0.0011 mm is 0.4331 units of 0.0001 in, which rounds to 0.0000 in"
    );
    assert!(
        !rounds_to_zero(0.0014, ContactLengthUnit::Inches),
        "0.0014 mm is 0.5512 units of 0.0001 in, which rounds to 0.0001 in"
    );
}
