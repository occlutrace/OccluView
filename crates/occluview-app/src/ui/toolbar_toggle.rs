use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme;

/// Icon, label, enabled and active state, tooltip, and compact flag for one toolbar button.
pub(crate) struct ToolbarToggle<'a> {
    icon: AppIcon,
    label: &'a str,
    enabled: bool,
    active: bool,
    tooltip: &'a str,
    compact: bool,
}

impl<'a> ToolbarToggle<'a> {
    /// Build a full toolbar toggle; `compact` defaults to `false`.
    pub(crate) const fn new(
        icon: AppIcon,
        label: &'a str,
        enabled: bool,
        active: bool,
        tooltip: &'a str,
    ) -> Self {
        Self {
            icon,
            label,
            enabled,
            active,
            tooltip,
            compact: false,
        }
    }

    /// Render icon-only at 30 points wide, hiding the label and active close glyph.
    pub(crate) const fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

fn toggle_width_for_label_width(label_width: f32, active: bool) -> f32 {
    35.0 + label_width + if active { 17.0 } else { 0.0 }
}

/// Width `toolbar_toggle` allocates for a non-compact toggle with `label`.
pub(crate) fn toolbar_toggle_width(ui: &egui::Ui, label: &str, active: bool) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(12.5),
        theme::ThemeTokens::from_ui(ui).text(),
    );
    toggle_width_for_label_width(galley.size().x, active)
}

/// Toolbar toggle.
pub(crate) fn toolbar_toggle(ui: &mut egui::Ui, control: ToolbarToggle<'_>) -> egui::Response {
    let ToolbarToggle {
        icon,
        label,
        enabled,
        active,
        tooltip,
        compact,
    } = control;
    let tokens = theme::ThemeTokens::from_ui(ui);
    let ink = if !enabled {
        ui.visuals().weak_text_color()
    } else if active {
        tokens.accent()
    } else {
        ui.visuals().widgets.inactive.fg_stroke.color
    };
    let font = egui::FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), ink);
    let icon_side = 15.0;
    let size = egui::vec2(
        if compact {
            30.0
        } else {
            toggle_width_for_label_width(galley.size().x, active)
        },
        if active { 26.0 } else { 22.0 },
    );
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, 4.0, tokens.accent().gamma_multiply(0.16));
        painter.rect_stroke(
            rect,
            4.0,
            egui::Stroke::new(1.0_f32, tokens.accent().gamma_multiply(0.75)),
            egui::StrokeKind::Middle,
        );
    } else if enabled && response.hovered() {
        painter.rect_filled(rect, 4.0, tokens.accent().gamma_multiply(0.10));
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            4.0,
            egui::Stroke::new(1.2_f32, tokens.accent()),
            egui::StrokeKind::Inside,
        );
    }
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 7.0 + icon_side * 0.5, rect.center().y),
        egui::Vec2::splat(icon_side),
    );
    crate::ui::icons::paint(painter, icon_rect, icon, ink);
    if !compact {
        painter.galley(
            egui::pos2(
                icon_rect.right() + 5.0,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            ink,
        );
    }
    if active && !compact {
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 8.0, rect.center().y),
            egui::vec2(10.0, 10.0),
        );
        crate::ui::icons::paint(painter, close_rect, AppIcon::Close, ink);
    }
    crate::ui::accessibility::button(&response, label, enabled, Some(active));
    response
        .on_hover_text(tooltip)
        .on_disabled_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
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
                                30.0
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
}
