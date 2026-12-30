//! Sculpt section of the mesh editor overlay with tool cells and live sliders.

use std::ops::RangeInclusive;

use eframe::egui;

use crate::i18n::{LocaleManager, message_id};
use crate::ids::SceneKey;
use crate::sculpt::tool::{SculptTip, SculptToolKind};
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, Segment, SliderRow};

use super::{MeshEditorAction, MeshEditorPanelState};

/// Scale factor converting a 0..=1 strength into a percentage.
const PERCENT_SCALE: f32 = 100.0;

/// Sculpt controls and the shared size and strength sliders.
pub(super) fn sculpt(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let action = theme::section(ui, locale, message_id!("meshedit-section-sculpt"), |ui| {
        let add = locale.tr(message_id!("meshedit-sculpt-addremove"));
        let add_hint = locale.tr(message_id!("meshedit-sculpt-addremove-hint"));
        let smooth = locale.tr(message_id!("meshedit-sculpt-smooth"));
        let smooth_hint = locale.tr(message_id!("meshedit-sculpt-smooth-hint"));
        let segments = [
            Segment {
                icon: Some(AppIcon::SculptAdd),
                label: &add,
                tooltip: Some(&add_hint),
                enabled,
                active: state.sculpt_armed == Some(SculptToolKind::AddRemove),
            },
            Segment {
                icon: Some(AppIcon::Smooth),
                label: &smooth,
                tooltip: Some(&smooth_hint),
                enabled,
                active: state.sculpt_armed == Some(SculptToolKind::Smooth),
            },
        ];
        match theme::segmented(ui, &segments) {
            Some(0) => Some(MeshEditorAction::ToggleSculpt(SculptToolKind::AddRemove)),
            Some(1) => Some(MeshEditorAction::ToggleSculpt(SculptToolKind::Smooth)),
            _ => None,
        }
    });
    sculpt_tip_row(ui, scene_key, enabled, locale);
    sculpt_settings_row(ui, scene_key, enabled, state.sculpt_armed, locale);
    action
}

fn sculpt_tip_row(ui: &mut egui::Ui, scene_key: SceneKey, enabled: bool, locale: &LocaleManager) {
    let ctx = ui.ctx().clone();
    let selected = super::sculpt_tip(&ctx, scene_key);
    theme::section(
        ui,
        locale,
        message_id!("meshedit-section-sculpt-tip"),
        |ui| {
            let labels: Vec<String> = SculptTip::ALL
                .iter()
                .map(|tip| locale.tr(tip.label_key()))
                .collect();
            let hints: Vec<String> = SculptTip::ALL
                .iter()
                .map(|tip| locale.tr(tip.hint_key()))
                .collect();
            let segments: Vec<Segment<'_>> = SculptTip::ALL
                .iter()
                .enumerate()
                .map(|(index, tip)| Segment {
                    icon: Some(tip_icon(*tip)),
                    label: &labels[index],
                    tooltip: Some(&hints[index]),
                    enabled,
                    active: selected == *tip,
                })
                .collect();
            if let Some(index) = theme::segmented(ui, &segments)
                && let Some(tip) = SculptTip::ALL.get(index)
            {
                super::set_sculpt_tip(&ctx, scene_key, *tip);
            }
        },
    );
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
}

struct SculptSliderControl<'a> {
    label: &'a str,
    value: &'a mut f32,
    value_label: String,
    range: RangeInclusive<f32>,
    step: f32,
    tooltip: &'a str,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Catalog strength values are stored as f32 after an f64 range step."
)]
fn sculpt_slider_row(
    ui: &mut egui::Ui,
    enabled: bool,
    control: SculptSliderControl<'_>,
) -> egui::Response {
    let width = sculpt_slider_width(ui.available_width());
    ui.set_width(width);
    let mut value = f64::from(*control.value);
    let outcome = theme::slider_row(
        ui,
        SliderRow {
            label: control.label,
            value: &mut value,
            range: f64::from(*control.range.start())..=f64::from(*control.range.end()),
            step: f64::from(control.step),
            value_text: control.value_label,
            enabled,
            tooltip: Some(control.tooltip),
        },
    );
    if outcome.changed {
        *control.value = value as f32;
    }
    outcome.response
}

fn sculpt_slider_width(available_width: f32) -> f32 {
    available_width.max(0.0)
}

#[cfg(test)]
mod tests;
