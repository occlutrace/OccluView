//! Overlay reentry tests: hidden surface ownership while a panel covers the viewport.

use std::sync::Arc;

use eframe::egui;

use crate::app::workspace;
use crate::mesh_editor::overlay;
use crate::sculpt::tool::SculptTip;

use super::super::test_support::{
    assert_history_navigation_restores, assert_overlay_reentry_keeps_the_hidden_centre_clear,
    run_overlay_frame, size_overlay_panels,
};
use super::super::{drain_sculpt_worker, flat_sculpt_fixture};

#[test]
fn sculpt_reentry_after_an_overlay_leaves_the_hidden_surface_untouched() {
    let (mut app, base) = flat_sculpt_fixture();
    let ctx = egui::Context::default();
    overlay::set_sculpt_radius_mm(&ctx, workspace::id::SceneKey::INITIAL, SculptTip::Ball, 0.5);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    let left = egui::pos2(700.0, 500.0);
    let hidden = egui::pos2(800.0, 500.0);
    let right = egui::pos2(900.0, 500.0);
    let button = |point, pressed| egui::Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    size_overlay_panels(&ctx, viewport);
    for events in [
        vec![egui::Event::PointerMoved(left), button(left, true)],
        vec![
            egui::Event::PointerMoved(hidden),
            egui::Event::PointerMoved(right),
        ],
        vec![button(right, false)],
    ] {
        run_overlay_frame(&mut app, &ctx, viewport, events, hidden);
        drain_sculpt_worker(&mut app, &ctx, "worker finishes the ray path");
    }
    assert!(app.workspace.scenes[0].tools.sculpt.stroke.is_none());
    let committed = Arc::clone(
        &app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .mesh,
    );
    assert_overlay_reentry_keeps_the_hidden_centre_clear(&committed);
    assert_history_navigation_restores(&mut app, &ctx, &base, &committed);
}
