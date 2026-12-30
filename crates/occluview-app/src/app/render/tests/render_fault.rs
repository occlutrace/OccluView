//! Terminal render faults reach the user, and an elapsed retry deadline wakes the UI.

#![allow(
    clippy::expect_used,
    reason = "Render fault tests assert fixture setup and the raised dialog."
)]

use std::time::Instant;

use eframe::egui;

use crate::app::test_support::{named_scene, test_app};

#[test]
fn section_render_fault_offers_graphics_retry() {
    use crate::cut::cut_manipulator::DiscPose;
    use crate::cut::probe_section::SliceProbe;

    let mut app = test_app("section-graphics-retry");
    app.workspace.scenes[0].document.scene = Some(named_scene("scan", 0.0).into());
    let ctx = egui::Context::default();
    let rendered = {
        let mut scene = app.active_context().expect("live test scene");
        scene.tools.cut_view.plant_from_probe(
            DiscPose {
                center: glam::Vec3::ZERO,
                plane_normal: glam::Vec3::Z,
                radius_mm: 4.0,
            },
            true,
            SliceProbe {
                entry: glam::Vec3::ZERO,
                exit: glam::Vec3::new(0.0, 0.0, 1.0),
                thickness_mm: 1.0,
            },
        );
        scene.render.offscreen_failed = true;
        scene.render.invalidation.request_redraw();
        scene.render_cut_now(&ctx)
    };

    assert!(
        !rendered,
        "a latched offscreen device must report the slice failure"
    );
    let dialog =
        app.ui.app_error.as_ref().expect(
            "a terminal offscreen fault during a section render must raise the retry dialog",
        );
    assert_eq!(
        dialog.action,
        crate::app::AppErrorAction::RetryGraphics,
        "the dialog must offer the graphics retry so the latched offscreen path can recover"
    );
}

#[test]
fn render_fault_waits_for_the_open_dialog() {
    let mut app = test_app("render-failure-dialog-defer");
    app.workspace.scenes[0].document.scene = Some(named_scene("scan", 0.0).into());
    app.ui.app_error = Some(crate::app::state_ui::AppErrorDialog {
        title: "Load error".to_owned(),
        summary: "The file could not be loaded.".to_owned(),
        details: "Invalid mesh".to_owned(),
        action: crate::app::AppErrorAction::None,
    });
    app.workspace.scenes[0].render.offscreen_failed = true;
    let ctx = egui::Context::default();

    app.active_context()
        .expect("live test scene")
        .render_now(&ctx);

    let dialog = app
        .ui
        .app_error
        .as_ref()
        .expect("the open error dialog stays");
    assert_eq!(
        dialog.title, "Load error",
        "a terminal offscreen failure must wait for the open dialog instead of replacing it"
    );
}

#[test]
fn an_elapsed_retry_deadline_wakes_the_ui() {
    let ctx = egui::Context::default();
    let mut app = test_app("elapsed-retry-wake");
    let context = app.active_context().expect("live test scene");
    context.render.offscreen_retry_after = Some(Instant::now());
    // Drain the repaints egui asks for itself on a fresh context.
    for _ in 0..8 {
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .drop_without_applying_deltas();
    }
    assert!(!ctx.has_requested_repaint());

    context.request_offscreen_retry_wake(&ctx);

    assert!(ctx.has_requested_repaint());
}
