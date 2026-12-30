//! Review frames of the dialog windows, for checking their look in any language.
//!
//! `cargo test -p occluview-app window_frames -- --ignored` writes PNGs to
//! `target/panel-frames`.

#![allow(
    clippy::panic,
    reason = "A review frame without its window is useless, so the test stops."
)]

use std::path::PathBuf;
use std::time::Instant;

use eframe::egui;
use occluview_mesh_edit::RepairReport;

use super::information_dialog::InformationDialog;
use super::state::SceneContext;
use super::state_ui::PendingReplaceOpen;
use super::test_support::test_app;
use super::workspace::state::CloseRequest;
use crate::dev::panel_frames::render;
use crate::measure::tool::MeasureMode;
use crate::settings::ThemePreference;

const SCREEN: egui::Vec2 = egui::vec2(1280.0, 720.0);

fn frame(name: &str, language: &'static str, draw: impl Fn(&mut SceneContext<'_>, &egui::Context)) {
    let mut app = test_app(name);
    app.ui.locale = crate::i18n::LocaleManager::for_tests_in(&[language]);
    render(
        &format!("{name}-{language}"),
        SCREEN,
        ThemePreference::Light,
        |ctx| {
            let Some(mut scene) = app.active_context() else {
                panic!("the test app has no scene");
            };
            draw(&mut scene, ctx);
        },
    );
}

#[test]
#[ignore = "writes review PNGs; run by name"]
fn window_frames() {
    for language in ["en", "ru", "de"] {
        frame("help", language, |scene, ctx| {
            scene.ui.information_dialog = InformationDialog::KeyboardMouse;
            scene.show_help_dialog(ctx);
        });
        frame("about", language, |scene, ctx| {
            scene.ui.information_dialog = InformationDialog::About;
            scene.show_about_dialog(ctx);
        });
        frame("licenses", language, |scene, ctx| {
            scene.ui.information_dialog = InformationDialog::ThirdPartyNotices;
            scene.show_third_party_window(ctx);
        });
        frame("guard-replace", language, |scene, ctx| {
            scene.ui.pending_replace_open = Some(PendingReplaceOpen {
                scene_key: scene.scene_key,
                paths: vec![PathBuf::from("upper-arch.stl")],
                source: "open",
                requested_at: Instant::now(),
            });
            scene.guard_pending_replace_open(ctx);
        });
        frame("repair", language, |scene, ctx| {
            scene.scene_ui.repair_report.present(
                "upper-arch.stl",
                RepairReport {
                    input_vertices: 120_400,
                    input_triangles: 240_100,
                    output_vertices: 119_980,
                    output_triangles: 239_760,
                    welded_vertices: 420,
                    removed_degenerate_triangles: 12,
                    removed_duplicate_triangles: 3,
                    split_nonmanifold_edges: 2,
                    ..RepairReport::default()
                },
            );
            scene.scene_ui.repair_report.ui(ctx, &scene.ui.locale);
        });
        frame("ruler", language, |scene, ctx| {
            scene.tools.measure.arm(MeasureMode::Ruler);
            scene.show_ruler_options(ctx, ctx.content_rect());
        });
        frame("settings", language, |scene, ctx| {
            egui::Popup::open_id(ctx, super::settings::popup::settings_popup_id());
            egui::Area::new(egui::Id::new("settings-frame-toggle")).show(ctx, |ui| {
                let response = super::settings::popup::show_settings_toolbar_toggle(
                    ui,
                    true,
                    &scene.ui.locale,
                    false,
                );
                scene.show_settings_popup(&response);
            });
        });

        let mut app = test_app("guard-close");
        app.ui.locale = crate::i18n::LocaleManager::for_tests_in(&[language]);
        render(
            &format!("guard-close-{language}"),
            SCREEN,
            ThemePreference::Light,
            |ctx| {
                app.workspace.close_request = Some(CloseRequest::Window);
                app.show_workspace_close_guard(ctx);
            },
        );
    }
}
