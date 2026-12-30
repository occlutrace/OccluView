//! Marquee and lasso selection gestures in the edit viewport.

use std::sync::Arc;

use eframe::egui;
use glam::Vec3;
use occluview_core::{Camera, Mesh, Scene, SceneMesh, Vertex};

use super::*;
use crate::app::OccluViewApp;
use crate::app::state_document::MeshSelectionDrag;
use crate::mesh_editor::overlay::EditorTab;

fn run_viewport_frame(
    ctx: &egui::Context,
    context: &mut SceneContext<'_>,
    viewport: egui::Rect,
    viewport_id: egui::Id,
    events: Vec<egui::Event>,
) {
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events,
            ..Default::default()
        },
        |ui| {
            let response = ui.interact(viewport, viewport_id, egui::Sense::click_and_drag());
            let _ = context.track_mesh_selection_drag(ui.ctx(), &response, viewport, false);
        },
    )
    .drop_without_applying_deltas();
}

#[test]
fn marquee_ends_at_the_release_pointer() {
    let ctx = egui::Context::default();
    let mesh = Mesh::new(
        Some("marquee".into()),
        vec![
            Vertex::at(Vec3::new(40.0, -60.0, 0.0)),
            Vertex::at(Vec3::new(60.0, -60.0, 0.0)),
            Vertex::at(Vec3::new(50.0, -40.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));
    assert!(
        context
            .document
            .edit_mode
            .begin_face_selection(&scene.meshes()[0], &scene)
    );
    assert!(context.document.edit_mode.set_lasso_armed(false));
    context.tools.editor_tab = EditorTab::EditMesh;
    context.render.camera = Some(Camera {
        yaw: 0.0,
        pitch: 0.0,
        orientation: None,
        orthographic_height: 400.0,
        distance: 100.0,
        near: 0.1,
        far: 1000.0,
        ..Camera::default()
    });

    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let viewport_id = egui::Id::new("marquee-selection-viewport");
    let press = egui::pos2(150.0, 150.0);
    let middle = egui::pos2(200.0, 200.0);
    let release = egui::pos2(300.0, 300.0);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    for events in [
        vec![egui::Event::PointerMoved(press)],
        vec![egui::Event::PointerMoved(press), button(press, true)],
        vec![egui::Event::PointerMoved(middle)],
        vec![egui::Event::PointerMoved(release), button(release, false)],
    ] {
        run_viewport_frame(&ctx, &mut context, viewport, viewport_id, events);
    }

    let scene = context.document.scene.as_ref().expect("scene");
    let selected = context
        .document
        .edit_mode
        .visible_selected_face_count(scene);
    assert_eq!(
        selected, 1,
        "a marquee pressed at (150, 150) and released at (300, 300) must include the face at screen (240..260, 240..260)"
    );
}

#[test]
fn lasso_point_uses_the_press_position() {
    let ctx = egui::Context::default();
    let (mut app, _) = scene_with_marked_faces(&ctx);
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.tools.editor_tab = EditorTab::EditMesh;
    assert!(context.document.edit_mode.lasso_armed());

    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let viewport_id = egui::Id::new("lasso-selection-viewport");
    let press = egui::pos2(100.0, 100.0);
    run_viewport_frame(
        &ctx,
        &mut context,
        viewport,
        viewport_id,
        vec![egui::Event::PointerMoved(press)],
    );
    run_viewport_frame(
        &ctx,
        &mut context,
        viewport,
        viewport_id,
        vec![
            egui::Event::PointerButton {
                pos: press,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerMoved(egui::pos2(200.0, 200.0)),
        ],
    );

    let Some(MeshSelectionDrag::Lasso { points }) = &context.document.mesh_selection_drag else {
        panic!("the press must start a lasso outline");
    };
    assert_eq!(
        points.first().copied(),
        Some(press),
        "a press at (100, 100) followed by a move to (200, 200) in the same frame must record the press position"
    );
}
