//! Best-fit matching settings of the Align window.

use eframe::egui;
use occluview_align::Orientation;

use crate::align::settings::AlignSettings;
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, EditableSliderRow, Segment, metrics};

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
    let header = disclosure(ui, &label, &format!("{value}{suffix}"), open);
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

/// A full-width row that opens a rare setting and shows its value while closed.
fn disclosure(ui: &mut egui::Ui, label: &str, value: &str, open: bool) -> egui::Response {
    let tokens = theme::ThemeTokens::from_ui(ui);
    let width = ui.available_width().max(1.0);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Sense::click(),
    );
    let ink = if response.hovered() {
        tokens.text()
    } else {
        tokens.text_weak()
    };
    let triangle = ui.interact(
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + metrics::SPACE_S, rect.center().y),
            egui::Vec2::splat(metrics::SPACE_M),
        ),
        response.id.with("triangle"),
        egui::Sense::hover(),
    );
    theme::paint_disclosure_icon(ui, if open { 1.0 } else { 0.0 }, &triangle);
    let painter = ui.painter();
    let font = egui::FontId::proportional(metrics::WINDOW_SECONDARY_PX);
    painter.text(
        egui::pos2(rect.left() + metrics::SPACE_XL, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        ink,
    );
    if !open {
        painter.text(
            egui::pos2(rect.right(), rect.center().y),
            egui::Align2::RIGHT_CENTER,
            value,
            font,
            ink,
        );
    }
    theme::paint_focus_ring(
        painter,
        &response,
        rect,
        metrics::RADIUS_CONTROL_PX,
        tokens.accent(),
    );
    crate::ui::accessibility::button(&response, label, true, Some(open));
    response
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
