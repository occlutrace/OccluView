//! The heatmap block of the Align Scans window: toggle, legend and deviation range.

use eframe::egui;

use crate::align::overlay;
use crate::align::panel::AlignPanelAction;
use crate::align::settings::{AlignSettings, DISPLAY_MAX_MM, WORKING_SCALE_MIN_MM};
use crate::ui::theme::{self, CheckboxRowSpec};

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
    let label = locale.tr(crate::i18n::message_id!("align-map-heatmap"));
    let hint = locale.tr(crate::i18n::message_id!("align-map-heatmap-hint"));
    let refused = if !gates.fit_ready {
        Some(locale.tr(crate::i18n::message_id!("align-map-requires-refine")))
    } else if gates.worker_failed {
        Some(locale.tr(crate::i18n::message_id!("align-status-worker-unavailable")))
    } else {
        Some(locale.tr(crate::i18n::message_id!("align-job-measure")))
    };
    let row = theme::checkbox_row(
        ui,
        CheckboxRowSpec {
            label: &label,
            checked: &mut settings.show_deviation,
            enabled: gates.enabled && gates.fit_ready,
            tooltip: Some(&hint),
            disabled_tooltip: refused.as_deref(),
        },
    );
    if row.changed {
        action = Some(if settings.show_deviation {
            AlignPanelAction::Measure
        } else {
            AlignPanelAction::HideMap
        });
    }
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
    let min_label = locale.tr(crate::i18n::message_id!("align-map-min"));
    let minimum = limit_row(
        ui,
        &min_label,
        &mut settings.min_display_mm,
        WORKING_SCALE_MIN_MM..=settings.scale_mm - DISPLAY_EPSILON_MM,
        &mm_suffix,
        enabled,
    );
    changed |= minimum.changed();
    overlay::paint_legend(ui, *settings, locale);
    let max_label = locale.tr(crate::i18n::message_id!("align-map-max"));
    let maximum = limit_row(
        ui,
        &max_label,
        &mut settings.scale_mm,
        settings.min_display_mm + DISPLAY_EPSILON_MM..=DISPLAY_MAX_MM,
        &mm_suffix,
        enabled,
    );
    changed |= maximum.changed();
    changed.then_some(AlignPanelAction::Measure)
}

#[expect(
    clippy::too_many_arguments,
    reason = "one call site; a struct would only rename these values"
)]
fn limit_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    suffix: &str,
    enabled: bool,
) -> egui::Response {
    let row = ui.allocate_ui_with_layout(
        egui::vec2(
            ui.available_width().max(1.0),
            theme::metrics::WINDOW_CONTROL_HEIGHT_PX,
        ),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(
                egui::RichText::new(label)
                    .size(theme::metrics::WINDOW_TEXT_PX)
                    .color(theme::ThemeTokens::from_ui(ui).text()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let drag = ui.add_enabled(
                    enabled,
                    egui::DragValue::new(value)
                        .range(range)
                        .speed(DISPLAY_SPEED)
                        .fixed_decimals(DISPLAY_DECIMALS)
                        .suffix(suffix),
                );
                crate::ui::accessibility::spin_button(&drag, label, enabled);
                drag
            })
            .inner
        },
    );
    row.inner
}

#[cfg(test)]
mod tests;
