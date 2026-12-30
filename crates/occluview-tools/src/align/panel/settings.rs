//! Best-fit matching settings cluster of the Align window.

use eframe::egui;
use occluview_align::Orientation;

use crate::align::settings::AlignSettings;
use crate::ui::theme::{self, CheckboxRowSpec, EditableSliderRow, Segment};

/// Minimum influence radius, in millimeters.
const INFLUENCE_MIN_MM: f64 = 0.2;

/// Maximum influence radius, in millimeters.
const INFLUENCE_MAX_MM: f64 = 10.0;

/// Drag speed of the influence radius value, in millimeters per point.
const INFLUENCE_SPEED: f64 = 0.1;

/// Step of the influence slider, in millimeters.
const INFLUENCE_STEP_MM: f64 = 0.05;

/// Digits shown in the influence value field.
const INFLUENCE_DECIMALS: usize = 2;

pub(super) fn matching(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let label = locale.tr(crate::i18n::message_id!("align-max-influence"));
    let hint = locale.tr(crate::i18n::message_id!("align-max-influence-hint"));
    let suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
    let _ = theme::editable_slider_row(
        ui,
        EditableSliderRow {
            label: &label,
            value: &mut settings.influence_radius_mm,
            range: INFLUENCE_MIN_MM..=INFLUENCE_MAX_MM,
            step: INFLUENCE_STEP_MM,
            speed: INFLUENCE_SPEED,
            suffix: &suffix,
            decimals: INFLUENCE_DECIMALS,
            enabled,
            tooltip: Some(&hint),
        },
    );
    orientation_controls(ui, &mut settings.orientation, enabled, locale);
}

fn orientation_controls(
    ui: &mut egui::Ui,
    orientation: &mut Orientation,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let either_hint = locale.tr(crate::i18n::message_id!("align-orientation-either-hint"));
    let facing_hint = locale.tr(crate::i18n::message_id!("align-orientation-facing-hint"));
    let values = [
        Orientation::Match,
        Orientation::Inverted,
        Orientation::Ignored,
    ];
    let labels: Vec<String> = values
        .iter()
        .map(|value| match value {
            Orientation::Match => locale.tr(crate::i18n::message_id!("align-orientation-match")),
            Orientation::Inverted => {
                locale.tr(crate::i18n::message_id!("align-orientation-inverted"))
            }
            Orientation::Ignored => {
                locale.tr(crate::i18n::message_id!("align-orientation-ignored"))
            }
        })
        .collect();
    let segments: Vec<Segment<'_>> = values
        .iter()
        .enumerate()
        .map(|(index, value)| Segment {
            icon: None,
            label: &labels[index],
            tooltip: Some(if *value == Orientation::Ignored {
                either_hint.as_str()
            } else {
                facing_hint.as_str()
            }),
            enabled,
            active: *orientation == *value,
        })
        .collect();
    if let Some(index) = theme::segmented(ui, &segments)
        && let Some(value) = values.get(index)
    {
        *orientation = *value;
    }
}

pub(super) fn exclude(
    ui: &mut egui::Ui,
    excluding: &mut bool,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let label = locale.tr(crate::i18n::message_id!("align-exclude"));
    let hint = locale.tr(crate::i18n::message_id!("align-exclude-hint"));
    let row = theme::checkbox_row(
        ui,
        CheckboxRowSpec {
            label: &label,
            checked: excluding,
            enabled,
            tooltip: Some(&hint),
            disabled_tooltip: None,
        },
    );
    let _ = row;
}

#[cfg(test)]
mod tests;
