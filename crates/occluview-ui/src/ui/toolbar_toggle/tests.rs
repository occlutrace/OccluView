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
