#![allow(
    clippy::expect_used,
    reason = "Pane paint tests assert fixture setup and expected paint output."
)]

use eframe::egui;

use crate::app::app_test_support::{named_scene, test_app};
use crate::app::workspace::commands::SplitSide;
use crate::measure::tool::MeasureMode;

#[test]
fn inactive_scene_keeps_its_ruler_visible_without_consuming_escape() {
    let mut app = test_app("inactive-ruler-annotation");
    let key = app.workspace.scenes[0].key;
    app.scene_context(key)
        .expect("first scene")
        .set_scene(named_scene("scan", 0.0), true);
    let ruler = &mut app.workspace.scenes[0].tools.measure;
    ruler.arm(MeasureMode::Ruler);
    ruler.place_ruler_point(glam::Vec3::ZERO);
    ruler.place_ruler_point(glam::Vec3::X);
    app.active_context()
        .expect("active scene")
        .queue_new_scene(SplitSide::Right);
    let ctx = egui::Context::default();
    app.apply_workspace_commands(&ctx);
    let texture = ctx.load_texture(
        "inactive-scene-frame",
        egui::ColorImage::filled([2, 2], egui::Color32::BLACK),
        egui::TextureOptions::LINEAR,
    );
    app.workspace.scenes[0].render.rendered = Some(crate::app::state_render::RenderedFrame {
        texture,
        pixels: vec![0; 16],
        size_px: [2, 2],
    });
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 600.0));
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            let mut scene = app.scene_context(key).expect("inactive scene");
            assert!(!scene.is_active);
            scene.show_pane(ui, bounds, bounds, &ctx);
            assert!(ctx.input(|input| input.key_pressed(egui::Key::Escape)));
        },
    );
    let expected = crate::measure::format::format_length(
        1.0,
        app.persistence.settings.unit_display,
        crate::i18n::catalog::NumberFormat::for_tag("en"),
    );
    assert!(
        output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::epaint::Shape::Text(text) if text.galley.text().contains(&expected))),
        "an inactive pane must still paint its ruler reading"
    );
    assert_eq!(app.workspace.scenes[0].tools.measure.ruler_count(), 1);
    output.drop_without_applying_deltas();
}
