use super::*;
use crate::ui::theme::ThemeTokens;

#[test]
fn focused_toolbar_toggle_paints_a_focus_ring() {
    let ctx = egui::Context::default();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(200.0, 60.0),
        )),
        ..Default::default()
    };
    ctx.run_ui(input(), |ui| {
        let response = toolbar_toggle(
            ui,
            ToolbarToggle::new(AppIcon::Ruler, "Label", true, false, "tooltip"),
        );
        response.request_focus();
    })
    .drop_without_applying_deltas();
    let mut output = ctx.run_ui(input(), |ui| {
        toolbar_toggle(
            ui,
            ToolbarToggle::new(AppIcon::Ruler, "Label", true, false, "tooltip"),
        );
    });
    output.textures_delta.clear();
    let accent = ThemeTokens::from_context(&ctx).accent();
    assert!(
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == accent && (rect.stroke.width - 1.2).abs() <= 0.01
            }
            _ => false,
        }),
        "focused inactive toolbar toggle must paint an accent focus ring"
    );
}

#[test]
fn toolbar_toggle_renders_in_every_state() {
    egui::__run_test_ui(|ui| {
        for icon in [AppIcon::Ruler, AppIcon::Thickness] {
            for enabled in [false, true] {
                for active in [false, true] {
                    for compact in [false, true] {
                        let response = toolbar_toggle(
                            ui,
                            ToolbarToggle::new(icon, "Label", enabled, active, "tooltip")
                                .compact(compact),
                        );
                        let expected = if compact {
                            metrics::TOOLBAR_TOGGLE_COMPACT_WIDTH_PX
                        } else {
                            toolbar_toggle_width(ui, "Label", active)
                        };
                        assert!(
                            (response.rect.width() - expected).abs() < 0.01,
                            "width {} != {expected} for compact={compact}, active={active}",
                            response.rect.width()
                        );
                    }
                }
            }
        }
    });
}

#[test]
fn close_glyph_keeps_its_right_edge_inset() {
    use egui::epaint::Primitive;

    let ctx = egui::Context::default();
    let mut toggle_rect = egui::Rect::NOTHING;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(200.0, 60.0),
            )),
            ..Default::default()
        },
        |ui| {
            toggle_rect = toolbar_toggle(
                ui,
                ToolbarToggle::new(AppIcon::Ruler, "Label", true, true, "tooltip"),
            )
            .rect;
        },
    );
    output.textures_delta.clear();
    let close_side = metrics::TOOLBAR_TOGGLE_CLOSE_PX;
    let close_right = ctx
        .tessellate(output.shapes, output.pixels_per_point)
        .into_iter()
        .find_map(|clipped| {
            let Primitive::Mesh(mesh) = clipped.primitive else {
                return None;
            };
            let min_x = mesh
                .vertices
                .iter()
                .map(|vertex| vertex.pos.x)
                .fold(f32::INFINITY, f32::min);
            let max_x = mesh
                .vertices
                .iter()
                .map(|vertex| vertex.pos.x)
                .fold(f32::NEG_INFINITY, f32::max);
            let min_y = mesh
                .vertices
                .iter()
                .map(|vertex| vertex.pos.y)
                .fold(f32::INFINITY, f32::min);
            let max_y = mesh
                .vertices
                .iter()
                .map(|vertex| vertex.pos.y)
                .fold(f32::NEG_INFINITY, f32::max);
            ((max_x - min_x - close_side).abs() <= 0.01
                && (max_y - min_y - close_side).abs() <= 0.01)
                .then_some(max_x)
        });
    let Some(close_right) = close_right else {
        panic!("active non-compact toolbar toggle must paint its close glyph");
    };
    let expected_right = toggle_rect.right() - metrics::TOOLBAR_TOGGLE_CLOSE_INSET_PX;
    assert!(
        (close_right - expected_right).abs() <= 0.01,
        "close glyph right edge {close_right} must sit {} points inside toggle right edge {}; \
         TOOLBAR_TOGGLE_CLOSE_INSET_PX documents the glyph inset from the right edge, but the \
         glyph is centered at right - inset so its edge inset is {}",
        metrics::TOOLBAR_TOGGLE_CLOSE_INSET_PX,
        toggle_rect.right(),
        metrics::TOOLBAR_TOGGLE_CLOSE_INSET_PX - close_side / 2.0,
    );
}
