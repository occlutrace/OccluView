//! Tests for Brush window placement clear of the Align panel.

use eframe::egui;

use super::{WINDOW_WIDTH, brush_default_pos};
use crate::align::brush::AlignBrush;
use crate::align::panel::roles::AlignRoles;
use crate::align::panel::{WINDOW_WIDTH as ALIGN_WINDOW_WIDTH, panel_default_pos};
use crate::i18n::LocaleManager;

#[test]
fn the_brush_window_opens_clear_of_the_align_window() {
    for width in [600.0, 1024.0, 1600.0] {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 768.0));
        let align = egui::Rect::from_min_size(
            panel_default_pos(viewport, 2),
            egui::vec2(ALIGN_WINDOW_WIDTH, 400.0),
        );
        let brush = egui::Rect::from_min_size(
            brush_default_pos(viewport, 2),
            egui::vec2(WINDOW_WIDTH, 300.0),
        );
        assert!(
            !brush.intersects(align),
            "{width}: brush {brush:?} covers the align window {align:?}"
        );
    }
}

fn mesh_selection_frame(
    ctx: &egui::Context,
    brush: &mut AlignBrush,
    roles: &AlignRoles,
    locale: &LocaleManager,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 400.0),
            )),
            events,
            ..Default::default()
        },
        |ui| {
            super::mesh_selection(ui, brush, roles, true, locale);
        },
    );
    output.textures_delta.clear();
    output
}

fn text_center_containing(output: &egui::FullOutput, needle: &str) -> Option<egui::Pos2> {
    output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text().contains(needle) => {
            Some(text.pos + text.galley.rect.center().to_vec2())
        }
        _ => None,
    })
}

#[test]
fn hovering_a_single_scan_target_shows_no_tooltip() {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    let mut brush = AlignBrush::default();
    let roles = AlignRoles {
        moving: "lower.stl".to_owned(),
        fixed: "upper.stl".to_owned(),
        implied: false,
    };
    let locale = LocaleManager::for_tests();

    let output = mesh_selection_frame(&ctx, &mut brush, &roles, &locale, Vec::new());
    let moving = text_center_containing(&output, "Moving");
    let both = text_center_containing(&output, "Both");
    assert!(moving.is_some(), "the Moving target must be rendered");
    assert!(both.is_some(), "the Both target must be rendered");
    let (Some(moving), Some(both)) = (moving, both) else {
        return;
    };

    let _ = mesh_selection_frame(
        &ctx,
        &mut brush,
        &roles,
        &locale,
        vec![egui::Event::PointerMoved(moving)],
    );
    let _ = mesh_selection_frame(&ctx, &mut brush, &roles, &locale, Vec::new());
    assert!(
        ctx.memory(|memory| memory.areas().visible_layer_ids())
            .iter()
            .all(|layer| layer.order != egui::Order::Tooltip),
        "a single scan target has no hint and must not open an empty tooltip"
    );

    let _ = mesh_selection_frame(
        &ctx,
        &mut brush,
        &roles,
        &locale,
        vec![egui::Event::PointerMoved(both)],
    );
    let _ = mesh_selection_frame(&ctx, &mut brush, &roles, &locale, Vec::new());
    assert!(
        ctx.memory(|memory| memory.areas().visible_layer_ids())
            .iter()
            .any(|layer| layer.order == egui::Order::Tooltip),
        "the Both target keeps its hint tooltip"
    );
}

#[test]
fn brush_window_stays_clear_of_the_layers_overlay() {
    for width in [600.0, 800.0, 1024.0, 1600.0] {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 768.0));
        let layers = crate::layers_overlay::layer_overlay_rect(viewport, 2);
        let brush = egui::Rect::from_min_size(
            brush_default_pos(viewport, 2),
            egui::vec2(WINDOW_WIDTH, 300.0),
        );
        assert!(
            !brush.intersects(layers),
            "{width}: brush {brush:?} covers the layers panel {layers:?}"
        );
    }
}
