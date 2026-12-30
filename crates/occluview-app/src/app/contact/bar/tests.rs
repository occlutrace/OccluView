#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use std::sync::Arc;

use crate::app::test_support::{named_scene, push_named_layer, test_app};
use crate::app::workspace::id::SceneKey;
use crate::contact::state::ContactPair;
use crate::contact::worker::ContactFailure;
use crate::i18n::message_id;
use crate::i18n::preference::UiLanguagePreference;

use super::*;

fn contact_bar_app(name: &str, status: ContactStatus) -> crate::app::OccluViewApp {
    let mut app = test_app(name);
    let mut scene = named_scene("subject", 0.0);
    let subject = scene.meshes()[0].id();
    let antagonist = push_named_layer(&mut scene, "antagonist", 0.1);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].tools.contacts.open(ContactPair {
        subject,
        antagonist,
    });
    app.workspace.scenes[0]
        .tools
        .contacts
        .status_override(status);
    app
}

#[test]
fn status_sentence_stays_out_of_the_pinned_actions() {
    let mut app = contact_bar_app("status-actions", ContactStatus::NoOverlap);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 768.0));
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(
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
    output.textures_delta.clear();
    let bar =
        occupied_contact_bar_rect(&ctx, SceneKey::INITIAL).expect("the bar publishes its rect");
    let sentence = app.ui.locale.tr(ContactStatus::NoOverlap.key());
    let text_rect = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == sentence.as_str() => {
                Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
            }
            _ => None,
        })
        .expect("the status sentence is painted");
    let actions_left = bar.right()
        - FRAME_PADDING_X
        - (DETAILS_BUTTON_WIDTH + CLOSE_BUTTON_WIDTH + theme::metrics::SPACE_M * 2.0);
    assert!(
        text_rect.right() <= actions_left,
        "the status sentence {text_rect:?} runs into the pinned actions at {actions_left}"
    );
    output.drop_without_applying_deltas();
}

#[test]
fn retry_label_fits_its_chip_in_russian() {
    let mut app = contact_bar_app(
        "retry-chip-ru",
        ContactStatus::Failed(ContactFailure::WorkerFailed),
    );
    app.ui
        .locale
        .set_preference(UiLanguagePreference::Explicit("ru"));
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut output = ctx.run_ui(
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
    output.textures_delta.clear();
    let retry = app.ui.locale.tr(message_id!("contact-retry"));
    let text_width = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == retry.as_str() => {
                Some(text.galley.size().x)
            }
            _ => None,
        })
        .expect("the retry label is painted");
    let chip = output
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|update| {
            update.nodes.iter().find_map(|(_, node)| {
                (node.label() == Some(retry.as_str()))
                    .then(|| node.bounds())
                    .flatten()
            })
        })
        .expect("the retry chip publishes its bounds");
    assert!(
        f64::from(text_width) <= chip.x1 - chip.x0,
        "the Russian retry label is {text_width} points wide for a {}-point chip",
        chip.x1 - chip.x0
    );
    output.drop_without_applying_deltas();
}

#[test]
fn focused_close_control_paints_an_accent_focus_ring() {
    let ctx = egui::Context::default();
    let locale = crate::i18n::LocaleManager::for_tests();
    let mut request = ContactBarRequest::default();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(120.0, 60.0),
            )),
            focused: true,
            events: vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            paint_close_control(ui, &locale, &mut request);
        },
    );
    output.textures_delta.clear();

    let accent = theme::ThemeTokens::from_context(&ctx).accent();
    assert!(
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == accent
                    && (rect.stroke.width - theme::metrics::FOCUS_STROKE_PX).abs() <= 0.01
                    && rect.stroke_kind == egui::StrokeKind::Inside
            }
            _ => false,
        }),
        "a focused contact close control must paint an accent focus ring inside its rect"
    );
}
