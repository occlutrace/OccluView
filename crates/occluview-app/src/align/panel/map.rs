//! The heatmap block of the Align Scans window: toggle, legend and deviation range.

use eframe::egui;

use crate::align::panel::AlignPanelAction;
use crate::align::settings::{AlignSettings, DISPLAY_MAX_MM, WORKING_SCALE_MIN_MM};
use crate::ui::icons::AppIcon;
use crate::{align::overlay, ui::ui_theme};

/// Show the Heatmap block; returns what the operator asked for.
pub(crate) fn show(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    fit_ready: bool,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    // The toggle can outlive the fit it was turned on for; a pose without an
    // authorized measurement draws no map.
    if !fit_ready {
        settings.show_deviation = false;
    }
    let mut action = heatmap_toggle(ui, settings, enabled && fit_ready, fit_ready, locale);
    if !fit_ready || !settings.show_deviation {
        return action;
    }

    action = action.or(display_range(ui, settings, enabled, locale));
    action
}

fn heatmap_toggle(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    enabled: bool,
    fit_ready: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        let glyph = ui
            .allocate_exact_size(egui::vec2(17.0, 17.0), egui::Sense::hover())
            .0;
        crate::ui::icons::paint(
            ui.painter(),
            glyph,
            AppIcon::Heatmap,
            if settings.show_deviation {
                ui_theme::ThemeTokens::from_ui(ui).accent()
            } else {
                ui_theme::ThemeTokens::from_ui(ui).text_muted()
            },
        );
        let mut shown = settings.show_deviation;
        if ui
            .add_enabled(
                enabled,
                egui::Checkbox::new(
                    &mut shown,
                    locale
                        .tr(crate::i18n::message_id!("align-map-heatmap"))
                        .as_str(),
                ),
            )
            .on_hover_text(locale.tr(crate::i18n::message_id!("align-map-heatmap-hint")))
            .on_disabled_hover_text(if fit_ready {
                locale.tr(crate::i18n::message_id!("align-job-measure"))
            } else {
                locale.tr(crate::i18n::message_id!("align-map-requires-refine"))
            })
            .changed()
        {
            settings.show_deviation = shown;
            action = Some(if shown {
                AlignPanelAction::Measure
            } else {
                AlignPanelAction::HideMap
            });
        }
    });
    action
}

/// Set the cool and hot absolute-deviation limits of the same color bar.
fn display_range(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let (min_mm, scale_mm) = settings.display_limits();
    // Keep both DragValue intervals non-empty; a persisted minimum may equal the maximum.
    settings.scale_mm = scale_mm.max(0.001);
    settings.min_display_mm = min_mm.min(settings.scale_mm - 0.001);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(locale.tr(crate::i18n::message_id!("align-map-min")));
        let minimum = ui.add_enabled(
            enabled,
            egui::DragValue::new(&mut settings.min_display_mm)
                .range(WORKING_SCALE_MIN_MM..=settings.scale_mm - 0.001)
                .speed(0.005)
                .fixed_decimals(3)
                .suffix(" mm"),
        );
        crate::ui::accessibility::spin_button(
            &minimum,
            &locale.tr(crate::i18n::message_id!("align-map-min")),
            enabled,
        );
        changed |= minimum.changed();
    });
    overlay::paint_legend(ui, *settings, locale);
    ui.horizontal(|ui| {
        ui.label(locale.tr(crate::i18n::message_id!("align-map-max")));
        let maximum = ui.add_enabled(
            enabled,
            egui::DragValue::new(&mut settings.scale_mm)
                .range(settings.min_display_mm + 0.001..=DISPLAY_MAX_MM)
                .speed(0.005)
                .fixed_decimals(3)
                .suffix(" mm"),
        );
        crate::ui::accessibility::spin_button(
            &maximum,
            &locale.tr(crate::i18n::message_id!("align-map-max")),
            enabled,
        );
        changed |= maximum.changed();
    });
    changed.then_some(AlignPanelAction::Measure)
}

#[cfg(test)]
#[path = "map_tests.rs"]
mod tests;

