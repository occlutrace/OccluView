//! Sculpt section of the mesh editor overlay with tool cells and live sliders.

use std::ops::RangeInclusive;

use eframe::egui;

use crate::i18n::{LocaleManager, message_id};
use crate::ids::SceneKey;
use crate::sculpt::tool::{SculptTip, SculptToolKind};
use crate::ui::accessibility::slider;
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, metrics};

use super::controls::{ToolCell, cell_row, section_heading, tool_cell};
use super::{MeshEditorAction, MeshEditorPanelState};

/// Scale factor converting a 0..=1 strength into a percentage.
const PERCENT_SCALE: f32 = 100.0;

/// Stroke width of the keyboard focus ring, in points.
const FOCUS_STROKE_PX: f32 = 1.25;

/// Sculpt controls and the shared size and strength sliders. The tip cells and
/// sliders write the live per-scene settings immediately; the tool cells return
/// an action.
pub(super) fn sculpt(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    section_heading(ui, locale, message_id!("meshedit-section-sculpt"));
    cell_row(ui, 2, |ui, width| {
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::SculptAdd,
                label: &locale.tr(message_id!("meshedit-sculpt-addremove")),
                tooltip: &locale.tr(message_id!("meshedit-sculpt-addremove-hint")),
                enabled,
                active: state.sculpt_armed == Some(SculptToolKind::AddRemove),
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ToggleSculpt(SculptToolKind::AddRemove));
        }
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::Smooth,
                label: &locale.tr(message_id!("meshedit-sculpt-smooth")),
                tooltip: &locale.tr(message_id!("meshedit-sculpt-smooth-hint")),
                enabled,
                active: state.sculpt_armed == Some(SculptToolKind::Smooth),
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ToggleSculpt(SculptToolKind::Smooth));
        }
    });
    sculpt_tip_row(ui, scene_key, enabled, locale);
    sculpt_settings_row(ui, scene_key, enabled, state.sculpt_armed, locale);
    action
}

fn sculpt_tip_row(ui: &mut egui::Ui, scene_key: SceneKey, enabled: bool, locale: &LocaleManager) {
    let ctx = ui.ctx().clone();
    let selected = super::sculpt_tip(&ctx, scene_key);
    section_heading(ui, locale, message_id!("meshedit-section-sculpt-tip"));
    cell_row(ui, SculptTip::ALL.len(), |ui, width| {
        for tip in SculptTip::ALL {
            if tool_cell(
                ui,
                ToolCell {
                    width,
                    icon: tip_icon(tip),
                    label: &locale.tr(tip.label_key()),
                    tooltip: &locale.tr(tip.hint_key()),
                    enabled,
                    active: selected == tip,
                },
            )
            .clicked()
            {
                super::set_sculpt_tip(&ctx, scene_key, tip);
            }
        }
    });
}

fn tip_icon(tip: SculptTip) -> AppIcon {
    match tip {
        SculptTip::Ball => AppIcon::TipBall,
        SculptTip::Knife => AppIcon::TipKnife,
        SculptTip::Cylinder => AppIcon::TipCylinder,
    }
}

/// Per-scene brush radius in millimeters and mode-specific strength.
fn sculpt_settings_row(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    enabled: bool,
    armed: Option<SculptToolKind>,
    locale: &LocaleManager,
) {
    let ctx = ui.ctx().clone();
    let tip = super::sculpt_tip(&ctx, scene_key);
    let kind = armed.unwrap_or(SculptToolKind::AddRemove);
    let (radius_min, radius_max) = tip.radius_range_mm();
    let (strength_min, strength_max) = kind.strength_range();
    let mut radius = super::sculpt_radius_mm(&ctx, scene_key, tip);
    let mut strength = super::sculpt_strength(&ctx, scene_key, kind);
    let number_format = locale.number_format();
    let radius_label = format!(
        "{} {}",
        number_format.decimal(f64::from(radius), 2),
        locale.tr(message_id!("unit-mm-suffix"))
    );
    let strength_label = format!(
        "{}%",
        number_format.decimal(f64::from(strength * PERCENT_SCALE), 0)
    );
    let radius_changed = sculpt_slider_row(
        ui,
        enabled,
        SculptSliderControl {
            label: &locale.tr(message_id!("meshedit-slider-size")),
            value: &mut radius,
            value_label: radius_label,
            range: radius_min..=radius_max,
            step: SculptTip::radius_step_mm(),
            tooltip: &locale.tr(message_id!("meshedit-slider-size-hint")),
        },
    )
    .changed();
    ui.add_space(metrics::SPACE_TIGHT_PX);
    let strength_changed = sculpt_slider_row(
        ui,
        enabled,
        SculptSliderControl {
            label: &locale.tr(message_id!("meshedit-slider-force")),
            value: &mut strength,
            value_label: strength_label,
            range: strength_min..=strength_max,
            step: kind.strength_step(),
            tooltip: &locale.tr(message_id!("meshedit-slider-force-hint")),
        },
    )
    .changed();
    if radius_changed {
        super::set_sculpt_radius_mm(&ctx, scene_key, tip, radius);
    }
    if strength_changed {
        super::set_sculpt_strength(&ctx, scene_key, kind, strength);
    }
    ui.add_space(metrics::SPACE_TIGHT_PX);
}

struct SculptSliderControl<'a> {
    label: &'a str,
    value: &'a mut f32,
    value_label: String,
    range: RangeInclusive<f32>,
    step: f32,
    tooltip: &'a str,
}

fn sculpt_slider_row(
    ui: &mut egui::Ui,
    enabled: bool,
    control: SculptSliderControl<'_>,
) -> egui::Response {
    let row_height = ui.spacing().interact_size.y;
    let slider_width = sculpt_slider_width(ui.available_width());
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(control.label)
                .size(metrics::FONT_SMALL_PX)
                .weak(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(&control.value_label)
                    .size(metrics::FONT_SMALL_PX)
                    .weak(),
            );
        });
    });
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            // `Slider` reads `ui.spacing().slider_width`, which `add_sized` does
            // not update; the default would hold the rail at 100 px.
            ui.spacing_mut().slider_width = slider_width;
            ui.add_sized(
                [slider_width, row_height],
                egui::Slider::new(control.value, control.range)
                    .clamping(egui::SliderClamping::Edits)
                    .show_value(false)
                    .step_by(f64::from(control.step))
                    .trailing_fill(true),
            )
        })
        .inner;
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.shrink(1.0),
            metrics::RADIUS_CELL_PX,
            egui::Stroke::new(FOCUS_STROKE_PX, theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    slider(&response, control.label, enabled, f64::from(*control.value));
    response.on_hover_text(control.tooltip)
}

fn sculpt_slider_width(available_width: f32) -> f32 {
    available_width.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculpt_slider_uses_the_full_panel_width() {
        assert!((sculpt_slider_width(212.0) - 212.0).abs() < f32::EPSILON);
        assert!(sculpt_slider_width(0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn sculpt_slider_widget_really_uses_the_full_panel_width() {
        let mut value = 0.75;
        let mut slider_rect = egui::Rect::NOTHING;
        egui::__run_test_ui(|ui| {
            ui.set_width(212.0);
            slider_rect = sculpt_slider_row(
                ui,
                true,
                SculptSliderControl {
                    label: "Size",
                    value: &mut value,
                    value_label: "0.75 mm".to_string(),
                    range: 0.25..=4.0,
                    step: 0.05,
                    tooltip: "Size",
                },
            )
            .rect;
        });
        assert!(
            (slider_rect.width() - 212.0).abs() < 0.01,
            "visible sculpt rail is {} px, expected the full 212 px panel",
            slider_rect.width()
        );
    }
}
