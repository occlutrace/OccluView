//! The heatmap block of the Align Scans window: toggle, legend and deviation range.

use eframe::egui;

use crate::align::panel::AlignPanelAction;
use crate::align::settings::{AlignSettings, DISPLAY_MAX_MM, WORKING_SCALE_MIN_MM};
use crate::ui::icons::AppIcon;
use crate::{align::overlay, ui::theme};

/// Size of the heatmap toggle glyph, in points.
const HEATMAP_GLYPH_PX: f32 = 17.0;

/// Smallest accepted display range step, in millimeters.
const DISPLAY_EPSILON_MM: f64 = 0.001;

/// Drag speed of the deviation range fields, in millimeters per point.
const DISPLAY_SPEED: f64 = 0.005;

/// Fraction digits shown in the deviation range fields.
const DISPLAY_DECIMALS: usize = 3;

#[derive(Clone, Copy)]
pub(super) struct HeatmapGates {
    pub(super) fit_ready: bool,
    pub(super) enabled: bool,
    pub(super) worker_failed: bool,
}

/// Show the heatmap block; returns the action the operator asked for.
pub(super) fn show(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    gates: HeatmapGates,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    if !gates.fit_ready {
        settings.show_deviation = false;
    }
    let mut action = heatmap_toggle(ui, settings, gates, locale);
    if !gates.fit_ready || !settings.show_deviation {
        return action;
    }

    action = action.or(display_range(ui, settings, gates.enabled, locale));
    action
}

fn heatmap_toggle(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    gates: HeatmapGates,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        let glyph = ui
            .allocate_exact_size(
                egui::vec2(HEATMAP_GLYPH_PX, HEATMAP_GLYPH_PX),
                egui::Sense::hover(),
            )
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
                gates.enabled && gates.fit_ready,
                egui::Checkbox::new(
                    &mut shown,
                    locale
                        .tr(crate::i18n::message_id!("align-map-heatmap"))
                        .as_str(),
                ),
            )
            .on_hover_text(locale.tr(crate::i18n::message_id!("align-map-heatmap-hint")))
            .on_disabled_hover_text(if !gates.fit_ready {
                locale.tr(crate::i18n::message_id!("align-map-requires-refine"))
            } else if gates.worker_failed {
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
    settings.scale_mm = scale_mm.max(DISPLAY_EPSILON_MM);
    settings.min_display_mm = min_mm.min(settings.scale_mm - DISPLAY_EPSILON_MM);
    let mm_suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(locale.tr(crate::i18n::message_id!("align-map-min")));
        let minimum = ui.add_enabled(
            enabled,
            egui::DragValue::new(&mut settings.min_display_mm)
                .range(WORKING_SCALE_MIN_MM..=settings.scale_mm - DISPLAY_EPSILON_MM)
                .speed(DISPLAY_SPEED)
                .fixed_decimals(DISPLAY_DECIMALS)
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
                .range(settings.min_display_mm + DISPLAY_EPSILON_MM..=DISPLAY_MAX_MM)
                .speed(DISPLAY_SPEED)
                .fixed_decimals(DISPLAY_DECIMALS)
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
mod tests;
