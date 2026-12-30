//! The heatmap block of the Align Scans window: toggle, legend and deviation range.

use eframe::egui;

use crate::align::overlay;
use crate::align::panel::AlignPanelAction;
use crate::align::settings::{AlignSettings, DISPLAY_MAX_MM, WORKING_SCALE_MIN_MM};
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, Segment};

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

/// The heatmap switch; returns the measurement request it makes.
pub(super) fn toggle(
    ui: &mut egui::Ui,
    width: f32,
    settings: &mut AlignSettings,
    gates: HeatmapGates,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    if !gates.fit_ready {
        settings.show_deviation = false;
    }
    let label = locale.tr(crate::i18n::message_id!("align-map-heatmap"));
    let enabled = gates.enabled && gates.fit_ready;
    let hint = if enabled {
        locale.tr(crate::i18n::message_id!("align-map-heatmap-hint"))
    } else if !gates.fit_ready {
        locale.tr(crate::i18n::message_id!("align-map-requires-refine"))
    } else if gates.worker_failed {
        locale.tr(crate::i18n::message_id!("align-status-worker-unavailable"))
    } else {
        locale.tr(crate::i18n::message_id!("align-job-measure"))
    };
    let segment = Segment {
        icon: Some(AppIcon::Heatmap),
        label: &label,
        tooltip: Some(&hint),
        enabled,
        active: settings.show_deviation,
    };
    if !theme::toggle_cell(ui, width, &segment).clicked() || !enabled {
        return None;
    }
    settings.show_deviation = !settings.show_deviation;
    Some(if settings.show_deviation {
        AlignPanelAction::Measure
    } else {
        AlignPanelAction::HideMap
    })
}

/// The legend and display range, shown while the map is up.
pub(super) fn range(
    ui: &mut egui::Ui,
    settings: &mut AlignSettings,
    gates: HeatmapGates,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    if !gates.fit_ready || !settings.show_deviation {
        return None;
    }
    display_range(ui, settings, gates.enabled, locale)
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
    let min_label = locale.tr(crate::i18n::message_id!("align-map-min"));
    let max_label = locale.tr(crate::i18n::message_id!("align-map-max"));
    let painted = *settings;
    let mut changed = false;
    // The bar, then its two ends as editable fields under their own colors.
    overlay::paint_legend(ui, painted, locale, |ui| {
        let width = ui.available_width().max(1.0);
        ui.allocate_ui_with_layout(
            egui::vec2(width, theme::metrics::WINDOW_CONTROL_HEIGHT_PX),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                let upper = settings.scale_mm - DISPLAY_EPSILON_MM;
                changed |= limit_field(
                    ui,
                    &mut settings.min_display_mm,
                    FieldSpec {
                        label: &min_label,
                        prefix: "≤ ",
                        suffix: &mm_suffix,
                        range: WORKING_SCALE_MIN_MM..=upper,
                        enabled,
                    },
                )
                .changed();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let lower = settings.min_display_mm + DISPLAY_EPSILON_MM;
                    changed |= limit_field(
                        ui,
                        &mut settings.scale_mm,
                        FieldSpec {
                            label: &max_label,
                            prefix: "≥ ",
                            suffix: &mm_suffix,
                            range: lower..=DISPLAY_MAX_MM,
                            enabled,
                        },
                    )
                    .changed();
                });
            },
        );
    });
    changed.then_some(AlignPanelAction::Measure)
}

struct FieldSpec<'a> {
    label: &'a str,
    prefix: &'a str,
    suffix: &'a str,
    range: std::ops::RangeInclusive<f64>,
    enabled: bool,
}

/// One end of the display range.
fn limit_field(ui: &mut egui::Ui, value: &mut f64, spec: FieldSpec<'_>) -> egui::Response {
    let drag = ui.add_enabled(
        spec.enabled,
        egui::DragValue::new(value)
            .range(spec.range)
            .speed(DISPLAY_SPEED)
            .fixed_decimals(DISPLAY_DECIMALS)
            .prefix(spec.prefix)
            .suffix(spec.suffix),
    );
    crate::ui::accessibility::spin_button(&drag, spec.label, spec.enabled);
    drag.on_hover_text(spec.label)
}

#[cfg(test)]
mod tests;
