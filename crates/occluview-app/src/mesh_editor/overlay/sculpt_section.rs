use eframe::egui;

use super::controls::tool_cell;
use super::sections::{cell_row, section_heading};
use super::{MeshEditorAction, MeshEditorPanelState};
use crate::app::workspace::id::SceneKey;
use crate::sculpt::tool::{SculptTip, SculptToolKind};
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme::{self, RADIUS_CELL};

/// Sculpt controls and the shared size and strength sliders. The tip cells and
/// sliders write the live per-scene settings immediately; the tool cells return
/// an action.
pub(super) fn sculpt(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    section_heading(
        ui,
        locale,
        crate::i18n::message_id!("meshedit-section-sculpt"),
    );
    cell_row(ui, 2, |ui, width| {
        if tool_cell(
            ui,
            width,
            AppIcon::SculptAdd,
            &locale.tr(crate::i18n::message_id!("meshedit-sculpt-addremove")),
            &locale.tr(crate::i18n::message_id!("meshedit-sculpt-addremove-hint")),
            enabled,
            state.sculpt_armed == Some(SculptToolKind::AddRemove),
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ToggleSculpt(SculptToolKind::AddRemove));
        }
        if tool_cell(
            ui,
            width,
            AppIcon::Smooth,
            &locale.tr(crate::i18n::message_id!("meshedit-sculpt-smooth")),
            &locale.tr(crate::i18n::message_id!("meshedit-sculpt-smooth-hint")),
            enabled,
            state.sculpt_armed == Some(SculptToolKind::Smooth),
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

fn sculpt_tip_row(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let ctx = ui.ctx().clone();
    let selected = super::sculpt_tip(&ctx, scene_key);
    section_heading(
        ui,
        locale,
        crate::i18n::message_id!("meshedit-section-sculpt-tip"),
    );
    cell_row(ui, SculptTip::ALL.len(), |ui, width| {
        for tip in SculptTip::ALL {
            if tool_cell(
                ui,
                width,
                tip_icon(tip),
                &locale.tr(tip.label_key()),
                &locale.tr(tip.hint_key()),
                enabled,
                selected == tip,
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
    locale: &crate::i18n::LocaleManager,
) {
    let ctx = ui.ctx().clone();
    let tip = super::sculpt_tip(&ctx, scene_key);
    let kind = armed.unwrap_or(SculptToolKind::AddRemove);
    let (radius_min, radius_max) = tip.radius_range_mm();
    let (strength_min, strength_max) = kind.strength_range();
    let mut radius = super::sculpt_radius_mm(&ctx, scene_key, tip);
    let mut strength = super::sculpt_strength(&ctx, scene_key, kind);
    let number_format = locale.number_format();
    let radius_label = format!("{} mm", number_format.decimal(f64::from(radius), 2));
    let strength_label = format!("{}%", number_format.decimal(f64::from(strength * 100.0), 0));
    let radius_changed = sculpt_slider_row(
        ui,
        enabled,
        SculptSliderControl {
            label: &locale.tr(crate::i18n::message_id!("meshedit-slider-size")),
            value: &mut radius,
            value_label: radius_label,
            range: radius_min..=radius_max,
            step: SculptTip::radius_step_mm(),
            tooltip: &locale.tr(crate::i18n::message_id!("meshedit-slider-size-hint")),
        },
    )
    .changed();
    ui.add_space(2.0);
    let strength_changed = sculpt_slider_row(
        ui,
        enabled,
        SculptSliderControl {
            label: &locale.tr(crate::i18n::message_id!("meshedit-slider-force")),
            value: &mut strength,
            value_label: strength_label,
            range: strength_min..=strength_max,
            step: kind.strength_step(),
            tooltip: &locale.tr(crate::i18n::message_id!("meshedit-slider-force-hint")),
        },
    )
    .changed();
    if radius_changed {
        super::set_sculpt_radius_mm(&ctx, scene_key, tip, radius);
    }
    if strength_changed {
        super::set_sculpt_strength(&ctx, scene_key, kind, strength);
    }
    ui.add_space(2.0);
}

struct SculptSliderControl<'a> {
    label: &'a str,
    value: &'a mut f32,
    value_label: String,
    range: std::ops::RangeInclusive<f32>,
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
        ui.label(egui::RichText::new(control.label).size(11.0).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(&control.value_label).size(11.0).weak());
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
            RADIUS_CELL,
            egui::Stroke::new(1.25_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::slider(enabled, f64::from(*control.value), control.label)
    });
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
