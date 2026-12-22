//! Best-fit matching settings cluster of the Align window.

use eframe::egui;
use occluview_align::Orientation;

use crate::align::settings::AlignSettings;
use crate::ui::theme;

/// Width reserved for the value editor beside the influence slider, in points.
const INFLUENCE_SLIDER_RESERVE_PX: f32 = 68.0;

/// Minimum influence slider width, in points.
const INFLUENCE_SLIDER_MIN_WIDTH_PX: f32 = 80.0;

/// Minimum influence radius, in millimeters.
const INFLUENCE_MIN_MM: f64 = 0.2;

/// Maximum influence radius, in millimeters.
const INFLUENCE_MAX_MM: f64 = 10.0;

/// Drag speed of the influence radius value, in millimeters per point.
const INFLUENCE_SPEED: f64 = 0.1;

pub(super) fn matching(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let slider_width =
        (ui.available_width() - INFLUENCE_SLIDER_RESERVE_PX).max(INFLUENCE_SLIDER_MIN_WIDTH_PX);
    ui.label(
        egui::RichText::new(locale.tr(crate::i18n::message_id!("align-max-influence")))
            .size(theme::metrics::FONT_SMALL_PX)
            .color(theme::ThemeTokens::from_ui(ui).text_muted()),
    )
    .on_hover_text(locale.tr(crate::i18n::message_id!("align-max-influence-hint")));
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = slider_width;
        ui.horizontal(|ui| {
            let range = INFLUENCE_MIN_MM..=INFLUENCE_MAX_MM;
            let slider = ui.add_enabled(
                enabled,
                egui::Slider::new(&mut settings.influence_radius_mm, range.clone())
                    .show_value(false),
            );
            crate::ui::accessibility::slider(
                &slider,
                &locale.tr(crate::i18n::message_id!("align-max-influence")),
                enabled,
                settings.influence_radius_mm,
            );
            slider.on_hover_text(locale.tr(crate::i18n::message_id!("align-max-influence-hint")));
            let mm_suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
            let value = ui.add_enabled(
                enabled,
                egui::DragValue::new(&mut settings.influence_radius_mm)
                    .range(range)
                    .speed(INFLUENCE_SPEED)
                    .suffix(mm_suffix),
            );
            crate::ui::accessibility::spin_button(
                &value,
                &locale.tr(crate::i18n::message_id!("align-max-influence")),
                enabled,
            );
            value.on_hover_text(locale.tr(crate::i18n::message_id!("align-max-influence-hint")));
        });
    });
    egui::CollapsingHeader::new(locale.tr(crate::i18n::message_id!("align-orientation-title")))
        .icon(theme::paint_disclosure_icon)
        .show(ui, |ui| {
            orientation_controls(ui, &mut settings.orientation, enabled, locale);
        });
}

fn orientation_controls(
    ui: &mut egui::Ui,
    orientation: &mut Orientation,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let either_hint = locale.tr(crate::i18n::message_id!("align-orientation-either-hint"));
    let facing_hint = locale.tr(crate::i18n::message_id!("align-orientation-facing-hint"));
    ui.add_enabled_ui(enabled, |ui| {
        for (value, label) in [
            (
                Orientation::Match,
                locale
                    .tr(crate::i18n::message_id!("align-orientation-match"))
                    .as_str(),
            ),
            (
                Orientation::Inverted,
                locale
                    .tr(crate::i18n::message_id!("align-orientation-inverted"))
                    .as_str(),
            ),
            (
                Orientation::Ignored,
                locale
                    .tr(crate::i18n::message_id!("align-orientation-ignored"))
                    .as_str(),
            ),
        ] {
            if ui
                .radio(*orientation == value, label)
                .on_hover_text(if value == Orientation::Ignored {
                    either_hint.as_str()
                } else {
                    facing_hint.as_str()
                })
                .clicked()
            {
                *orientation = value;
            }
        }
    });
}

pub(super) fn exclude(
    ui: &mut egui::Ui,
    excluding: &mut bool,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    ui.add_enabled_ui(enabled, |ui| {
        ui.checkbox(
            excluding,
            locale
                .tr(crate::i18n::message_id!("align-exclude"))
                .as_str(),
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-exclude-hint")));
    });
}

#[cfg(test)]
mod tests;
