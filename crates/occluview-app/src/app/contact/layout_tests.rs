//! Placement of the contact strip and details popover.
#![allow(clippy::expect_used)]

use eframe::egui;
use occluview_core::{Scene, SceneMesh};
use std::sync::Arc;

use super::bar::{LEGEND_MIN_WIDTH, contact_bar_legend_width, contact_bar_rect};
use super::details::contact_details_rect;
use super::tests::{open_contacts_on, triangle};
use crate::app::app_test_support::test_app;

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
    // Narrow failed-state bar: the left chrome, depth slider and action group
    // leave less than the legend's minimum width.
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

#[test]
fn contact_details_popover_stays_inside_a_short_viewport() {
    let mut app = test_app("contact-details-short-viewport");
    let mut scene = Scene::new();
    for step in 0_u8..11 {
        scene.add(SceneMesh::new(triangle(0.0, f32::from(step) * 0.1)));
    }
    let first = scene.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    app.workspace.scenes[0].tools.contacts.toggle_details();
    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 320.0));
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

    let details = contact_details_rect(&ctx, super::super::workspace::id::SceneKey::INITIAL)
        .expect("details drawn");
    assert!(
        viewport.contains_rect(details),
        "the details popover must stay inside the viewport: {details:?}"
    );
    assert!(details.height() > 0.0, "the popover must still draw");
}

#[test]
fn contact_details_stay_inside_a_narrow_viewport() {
    let mut app = test_app("contact-details-narrow-viewport");
    let mut scene = Scene::new();
    for step in 0_u8..11 {
        scene.add(SceneMesh::new(triangle(0.0, f32::from(step) * 0.1)));
    }
    let first = scene.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    app.workspace.scenes[0].tools.contacts.toggle_details();
    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(260.0, 800.0));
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

    let details = contact_details_rect(&ctx, super::super::workspace::id::SceneKey::INITIAL)
        .expect("details drawn");
    assert!(
        viewport.contains_rect(details),
        "the popover must narrow to the viewport: {details:?}"
    );
    assert!(details.height() > 0.0, "the popover must still draw");
}
