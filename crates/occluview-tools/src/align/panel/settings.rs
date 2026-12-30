//! Best-fit matching settings of the Align window.

use eframe::egui;
use occluview_align::Orientation;

use crate::align::settings::AlignSettings;
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, EditableSliderRow, Segment};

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

/// How the two surfaces face each other: three pictured choices, one word each.
pub(super) fn orientation(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    orientation_controls(ui, &mut settings.orientation, enabled, locale);
}

/// The search radius, folded away under its current value.
pub(super) fn influence(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let label = locale.tr(crate::i18n::message_id!("align-max-influence"));
    let hint = locale.tr(crate::i18n::message_id!("align-max-influence-hint"));
    let suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
    let value = locale
        .number_format()
        .decimal(settings.influence_radius_mm, INFLUENCE_DECIMALS);
    let open_id = ui.id().with("align-influence-open");
    let mut open = ui
        .data(|data| data.get_temp::<bool>(open_id))
        .unwrap_or(false);
    let header = theme::disclosure(ui, &label, &format!("{value}{suffix}"), open);
    if header.on_hover_text(&hint).clicked() {
        open = !open;
        ui.data_mut(|data| data.insert_temp(open_id, open));
    }
    if !open {
        return;
    }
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
}

fn orientation_controls(
    ui: &mut egui::Ui,
    orientation: &mut Orientation,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let choices = [
        (
            Orientation::Match,
            AppIcon::OrientSame,
            crate::i18n::message_id!("align-orient-same"),
            crate::i18n::message_id!("align-orientation-match"),
        ),
        (
            Orientation::Inverted,
            AppIcon::OrientFacing,
            crate::i18n::message_id!("align-orient-facing"),
            crate::i18n::message_id!("align-orientation-inverted"),
        ),
        (
            Orientation::Ignored,
            AppIcon::OrientAny,
            crate::i18n::message_id!("align-orient-any"),
            crate::i18n::message_id!("align-orientation-ignored"),
        ),
    ];
    let either = locale.tr(crate::i18n::message_id!("align-orientation-either-hint"));
    let words: Vec<(String, String)> = choices
        .iter()
        .map(|(value, _, label, hint)| {
            let mut hint = locale.tr(*hint);
            if *value == Orientation::Ignored {
                hint = format!("{hint}\n{either}");
            }
            (locale.tr(*label), hint)
        })
        .collect();
    let segments: Vec<Segment<'_>> = choices
        .iter()
        .zip(&words)
        .map(|((value, icon, _, _), (label, hint))| Segment {
            icon: Some(*icon),
            label,
            tooltip: Some(hint),
            enabled,
            active: *orientation == *value,
        })
        .collect();
    if let Some(index) = theme::picture_choice(ui, &segments)
        && let Some((value, ..)) = choices.get(index)
    {
        *orientation = *value;
    }
}

/// The switch that arms the exclusion brush.
pub(super) fn exclude(
    ui: &mut egui::Ui,
    width: f32,
    excluding: &mut bool,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let label = locale.tr(crate::i18n::message_id!("align-exclude"));
    let hint = locale.tr(crate::i18n::message_id!("align-exclude-hint"));
    let segment = Segment {
        icon: Some(AppIcon::MaskBrush),
        label: &label,
        tooltip: Some(&hint),
        enabled,
        active: *excluding,
    };
    if theme::toggle_cell(ui, width, &segment).clicked() && enabled {
        *excluding = !*excluding;
    }
}

#[cfg(test)]
mod tests;
