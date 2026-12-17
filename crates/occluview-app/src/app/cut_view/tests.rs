#![allow(
    clippy::expect_used,
    reason = "Cut View tests assert fixture setup and expected viewport state."
)]

use super::*;
use crate::app::test_support::{named_scene, push_named_layer, test_app};
use crate::layers_overlay;

#[test]
fn raw_press_ownership_uses_event_position_instead_of_final_hover() {
    let mut app = test_app("viewport-press-owner");
    app.workspace.scenes[0].document.scene = Some(Arc::new(named_scene("scan", 0.0)));
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(screen.center())],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_response(ui.available_size(), egui::Sense::drag());
            let layers = layers_overlay::layer_overlay_rect(response.rect, 1);
            assert!(
                !app.active_context()
                    .expect("live test scene")
                    .viewport_press_owned(&ctx, &response, layers.center())
            );
            assert!(
                app.active_context()
                    .expect("live test scene")
                    .viewport_press_owned(&ctx, &response, response.rect.center())
            );
            assert!(
                !app.active_context()
                    .expect("live test scene")
                    .viewport_press_owned(
                        &ctx,
                        &response,
                        response.rect.right_bottom() + egui::vec2(10.0, 10.0)
                    )
            );
        },
    )
    .drop_without_applying_deltas();
}

#[test]
fn contact_controls_own_the_frame_that_closes_them_and_release_the_next() {
    let mut app = test_app("viewport-contact-owner");
    let mut scene = named_scene("subject", 0.0);
    let subject = scene.meshes()[0].id();
    let antagonist = push_named_layer(&mut scene, "antagonist", 2.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0]
        .tools
        .contacts
        .open(crate::contact::state::ContactPair {
            subject,
            antagonist,
        });
    app.workspace.scenes[0].tools.contacts.toggle_details();
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut details_point = None;
    for closing_frame in [true, false] {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let response = ui.allocate_response(ui.available_size(), egui::Sense::drag());
                let _ = app
                    .active_context()
                    .expect("live test scene")
                    .show_contact_bar(ui, response.rect, &ctx);
                if closing_frame {
                    let bar = super::super::contact::occupied_contact_bar_rect(
                        &ctx,
                        super::super::workspace::id::SceneKey::INITIAL,
                    )
                    .expect("bar drawn");
                    let details = super::super::contact::occupied_contact_details_rect(
                        &ctx,
                        super::super::workspace::id::SceneKey::INITIAL,
                    )
                    .expect("details drawn");
                    assert!(details.height() > 0.0);
                    details_point = Some(details.center());
                    app.workspace.scenes[0].tools.contacts.close();
                    assert!(
                        !app.active_context()
                            .expect("live test scene")
                            .viewport_press_owned(&ctx, &response, bar.center())
                    );
                    assert!(
                        !app.active_context()
                            .expect("live test scene")
                            .viewport_press_owned(&ctx, &response, details.center())
                    );
                } else {
                    assert!(
                        super::super::contact::occupied_contact_details_rect(
                            &ctx,
                            super::super::workspace::id::SceneKey::INITIAL
                        )
                        .is_none()
                    );
                    assert!(
                        app.active_context()
                            .expect("live test scene")
                            .viewport_press_owned(
                                &ctx,
                                &response,
                                details_point.expect("previous panel position")
                            )
                    );
                }
            },
        )
        .drop_without_applying_deltas();
    }
}
