//! Placement of the contact strip and details popover.

#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use std::sync::Arc;

use eframe::egui;
use occluview_core::{Scene, SceneMesh};

use super::super::bar::{LEGEND_MIN_WIDTH, contact_bar_legend_width, contact_bar_rect};
use super::super::details::occupied_contact_details_rect;
use super::{open_contacts_on, triangle};
use crate::app::test_support::test_app;
use crate::app::workspace::id::SceneKey;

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

#[test]
fn contact_bar_legend_drops_before_it_crowds_the_actions() {
    let crowded = contact_bar_legend_width(682.0, 228.0, 220.0);
    assert!(
        crowded < LEGEND_MIN_WIDTH,
        "the legend must drop before it overlaps the actions: {crowded}"
    );

    let roomy = contact_bar_legend_width(920.0, 228.0, 220.0);
    assert!(
        roomy >= LEGEND_MIN_WIDTH,
        "a wide bar still shows the legend: {roomy}"
    );
}

fn details_rect_in_viewport(test_name: &str, viewport: egui::Rect) -> Option<egui::Rect> {
    let mut app = test_app(test_name);
    let mut scene = Scene::new();
    for step in 0_u8..11 {
        scene.add(SceneMesh::new(triangle(0.0, f32::from(step) * 0.1)));
    }
    let first = scene.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    app.workspace.scenes[0].tools.contacts.toggle_details();
    let ctx = egui::Context::default();
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_response(ui.available_size(), egui::Sense::drag());
            let _ = app
                .active_context()
                .expect("live test scene")
                .show_contact_bar(ui, response.rect, &ctx);
        },
    )
    .drop_without_applying_deltas();

    occupied_contact_details_rect(&ctx, SceneKey::INITIAL)
}

#[test]
fn contact_details_popover_stays_inside_a_short_viewport() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 320.0));
    let details = details_rect_in_viewport("contact-details-short-viewport", viewport)
        .expect("details drawn");
    assert!(
        viewport.contains_rect(details),
        "the details popover must stay inside the viewport: {details:?}"
    );
    assert!(details.height() > 0.0, "the popover must still draw");
}

#[test]
fn contact_details_stay_inside_a_narrow_viewport() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(260.0, 800.0));
    let details = details_rect_in_viewport("contact-details-narrow-viewport", viewport)
        .expect("details drawn");
    assert!(
        viewport.contains_rect(details),
        "the popover must narrow to the viewport: {details:?}"
    );
    assert!(details.height() > 0.0, "the popover must still draw");
}

#[test]
fn details_popover_stays_inside_a_short_narrow_viewport() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 320.0));
    let details =
        details_rect_in_viewport("contact-details-short-narrow", viewport).expect("details drawn");
    assert!(
        viewport.contains_rect(details),
        "the details popover must stay inside a short narrow viewport: {details:?}"
    );
}
