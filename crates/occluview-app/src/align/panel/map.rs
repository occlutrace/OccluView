//! The heatmap block of the Align Scans window: toggle, legend and deviation range.

use eframe::egui;

use crate::align::panel::AlignPanelAction;
use crate::align::settings::{AlignSettings, DISPLAY_MAX_MM, WORKING_SCALE_MIN_MM};
use crate::ui::icons::AppIcon;
use crate::{align::overlay, ui::theme};

/// Show the heatmap block; returns the action the operator asked for.
#[expect(
    clippy::too_many_arguments,
    reason = "Heatmap block takes UI, settings, fit/enabled gates, worker failure, and locale."
)]
pub(super) fn show(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    fit_ready: bool,
    enabled: bool,
    worker_failed: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    if !fit_ready {
        settings.show_deviation = false;
    }
    let mut action = heatmap_toggle(
        ui,
        settings,
        fit_ready,
        enabled && fit_ready,
        worker_failed,
        locale,
    );
    if !fit_ready || !settings.show_deviation {
        return action;
    }

    action = action.or(display_range(ui, settings, enabled, locale));
    action
}

#[expect(
    clippy::too_many_arguments,
    reason = "Heatmap toggle takes UI, settings, fit/enabled gates, worker failure, and locale."
)]
fn heatmap_toggle(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    fit_ready: bool,
    enabled: bool,
    worker_failed: bool,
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
                theme::ThemeTokens::from_ui(ui).accent()
            } else {
                theme::ThemeTokens::from_ui(ui).text_muted()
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
            .on_disabled_hover_text(if !fit_ready {
                locale.tr(crate::i18n::message_id!("align-map-requires-refine"))
            } else if worker_failed {
                locale.tr(crate::i18n::message_id!("align-status-worker-unavailable"))
            } else {
                locale.tr(crate::i18n::message_id!("align-job-measure"))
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

fn display_range(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let (min_mm, scale_mm) = settings.display_limits();
    settings.scale_mm = scale_mm.max(0.001);
    settings.min_display_mm = min_mm.min(settings.scale_mm - 0.001);
    let mm_suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(locale.tr(crate::i18n::message_id!("align-map-min")));
        let minimum = ui.add_enabled(
            enabled,
            egui::DragValue::new(&mut settings.min_display_mm)
                .range(WORKING_SCALE_MIN_MM..=settings.scale_mm - 0.001)
                .speed(0.005)
                .fixed_decimals(3)
                .suffix(mm_suffix.clone()),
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
                .suffix(mm_suffix),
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
