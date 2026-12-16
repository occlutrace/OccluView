//! Press preparation tests: keeping the press ray while the surface session prepares.

use eframe::egui;

use crate::i18n::message_id;
use crate::sculpt::tool::SculptToolKind;

use super::super::{app_with_an_edit_session, sculpt_camera};

#[test]
fn sculpt_press_keeps_its_ray_while_the_surface_session_prepares() {
    let mut app = app_with_an_edit_session("sculpt-cursor-readiness");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].render.camera = Some(sculpt_camera(2.0));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    assert!(
        !scene.meshes()[0].mesh.bvh_is_ready(),
        "the fixture must start cold, or there is nothing to prove"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.worker.is_none(),
        "and no prepared worker may exist yet"
    );

    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    let press_point = egui::pos2(900.0, 400.0);
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(press_point)],
            ..Default::default()
        },
        |ui| {
            ui.allocate_rect(screen, egui::Sense::click_and_drag());
        },
    )
    .drop_without_applying_deltas();

    let press = egui::RawInput {
        screen_rect: Some(screen),
        events: vec![egui::Event::PointerButton {
            pos: press_point,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    ctx.run_ui(press, |ui| {
        let response = ui.allocate_rect(screen, egui::Sense::click_and_drag());
        assert!(
            response.contains_pointer(),
            "the pointer is inside the viewport"
        );
        assert!(
            app.active_context()
                .expect("live test scene")
                .viewport_press_owned(ui.ctx(), &response, press_point),
            "the preparation fixture must press the scene outside overlay controls"
        );
        let _ = app
            .active_context()
            .expect("live test scene")
            .handle_sculpt_drag(ui.ctx(), &response, false);
    })
    .drop_without_applying_deltas();

    assert!(
        app.workspace.scenes[0].tools.sculpt.stroke.is_none(),
        "a cold surface must not start a stroke it cannot sample"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.pending_presses.len(),
        1,
        "the valid pointer ray stays queued while the surface session prepares"
    );
    assert_eq!(
        app.workspace.scenes[0].presentation.status_message,
        Some(app.ui.locale.tr(message_id!("sculpt-preparing"))),
        "the operator is told the brush is still preparing rather than getting a dead press"
    );
}
