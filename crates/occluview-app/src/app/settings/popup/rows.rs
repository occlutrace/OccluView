//! Settings popup rows: checkbox, slider, deferred commit, and segmented controls.

use eframe::egui;

use crate::i18n::LocaleManager;
use crate::ui::theme::{self, CheckboxRowSpec, Segment};

use super::{ROW_HEIGHT, SettingsAction};

/// Checkbox on a fixed-height row; returns the new value when it changes.
pub(super) fn checkbox_row(
    ui: &mut egui::Ui,
    label: &str,
    hint: Option<String>,
    value: bool,
) -> Option<bool> {
    let mut checked = value;
    let row = theme::checkbox_row(
        ui,
        CheckboxRowSpec {
            label,
            checked: &mut checked,
            enabled: true,
            tooltip: hint.as_deref(),
            disabled_tooltip: None,
        },
    );
    row.changed.then_some(checked)
}

/// Step size of the settings slider.
const SLIDER_STEP: f64 = 0.05;
/// Digits shown in slider value readouts.
const SLIDER_DECIMALS: usize = 2;
/// Minimum space left for a row name beside a segmented control, in points.
const MIN_LABEL_WIDTH_PX: f32 = 48.0;

pub(super) struct SliderRow<'a> {
    pub(super) label: &'a str,
    pub(super) value: f32,
    pub(super) range: std::ops::RangeInclusive<f32>,
    pub(super) suffix: &'a str,
    pub(super) tooltip: &'a str,
}

struct SliderCommit<F> {
    defer_pointer_commit: bool,
    action_for: F,
}

/// Numeric slider row with immediate preview.
pub(super) fn slider_f32_row(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    row: SliderRow<'_>,
    action: &mut Option<SettingsAction>,
    action_for: fn(f32) -> SettingsAction,
) {
    slider_f32_row_inner(
        ui,
        locale,
        row,
        action,
        SliderCommit {
            defer_pointer_commit: false,
            action_for: |value, _commit| action_for(value),
        },
    );
}

/// Collect UI scale changes while dragging and mark them for persistence only on release.
pub(super) fn slider_row_deferred_commit(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    row: SliderRow<'_>,
    action: &mut Option<SettingsAction>,
) {
    slider_f32_row_inner(
        ui,
        locale,
        row,
        action,
        SliderCommit {
            defer_pointer_commit: true,
            action_for: |value, commit| SettingsAction::SetUiScale { value, commit },
        },
    );
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Settings values are stored as f32 after an f64 slider step."
)]
fn slider_f32_row_inner<F>(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    row: SliderRow<'_>,
    action: &mut Option<SettingsAction>,
    commit: SliderCommit<F>,
) where
    F: Fn(f32, bool) -> SettingsAction,
{
    let SliderRow {
        label,
        value,
        range,
        suffix,
        tooltip,
    } = row;
    let SliderCommit {
        defer_pointer_commit,
        action_for,
    } = commit;
    let value_text = format!(
        "{}{suffix}",
        locale
            .number_format()
            .decimal(f64::from(value), SLIDER_DECIMALS)
    );
    let mut edit = f64::from(value);
    let change = theme::slider_row(
        ui,
        theme::SliderRow {
            label,
            value: &mut edit,
            range: f64::from(*range.start())..=f64::from(*range.end()),
            step: SLIDER_STEP,
            value_text,
            enabled: true,
            tooltip: Some(tooltip),
        },
    );
    let edit = edit as f32;
    if change.changed || (defer_pointer_commit && change.drag_stopped) {
        let commit_now = !defer_pointer_commit || !change.pointer_down || change.drag_stopped;
        *action = Some(action_for(edit, commit_now));
    }
}

/// Label plus right-aligned enum selector.
pub(super) struct SegmentedRow<'a, T, F> {
    pub(super) label: &'a str,
    pub(super) current: T,
    pub(super) options: &'a [T],
    pub(super) label_of: F,
}

pub(super) fn segmented_row<T: Copy + PartialEq, F>(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    row: SegmentedRow<'_, T, F>,
    action: &mut Option<SettingsAction>,
    action_for: fn(T) -> SettingsAction,
) where
    F: Fn(T, &LocaleManager) -> String,
{
    let SegmentedRow {
        label,
        current,
        options,
        label_of,
    } = row;
    let labels: Vec<String> = options
        .iter()
        .map(|option| label_of(*option, locale))
        .collect();
    let segments: Vec<Segment<'_>> = options
        .iter()
        .enumerate()
        .map(|(index, option)| Segment {
            icon: None,
            label: &labels[index],
            tooltip: None,
            enabled: true,
            active: current == *option,
        })
        .collect();
    let control_width = theme::segmented_measure(ui, &segments);
    let total = ui.available_width().max(1.0);
    let gap = theme::metrics::WINDOW_ROW_GAP_PX;
    let label_width = total - control_width - gap;
    if label_width >= MIN_LABEL_WIDTH_PX {
        let tokens = theme::ThemeTokens::from_ui(ui);
        let galley = ui.painter().layout(
            label.to_owned(),
            egui::FontId::proportional(theme::metrics::WINDOW_TEXT_PX),
            tokens.text(),
            label_width,
        );
        let row_height = ROW_HEIGHT.max(galley.size().y + theme::metrics::SPACE_XS);
        ui.allocate_ui_with_layout(
            egui::vec2(total, row_height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                let (label_rect, _) = ui
                    .allocate_exact_size(egui::vec2(label_width, row_height), egui::Sense::hover());
                ui.painter().galley(
                    egui::pos2(
                        label_rect.left(),
                        label_rect.center().y - galley.size().y * 0.5,
                    ),
                    galley,
                    tokens.text(),
                );
                let chosen = ui
                    .allocate_ui_with_layout(
                        egui::vec2(control_width, row_height),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_width(control_width);
                            theme::segmented(ui, &segments)
                        },
                    )
                    .inner;
                if let Some(index) = chosen
                    && let Some(option) = options.get(index)
                {
                    *action = Some(action_for(*option));
                }
            },
        );
    } else {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(label).size(theme::metrics::WINDOW_TEXT_PX));
            if let Some(index) = theme::segmented(ui, &segments)
                && let Some(option) = options.get(index)
            {
                *action = Some(action_for(*option));
            }
        });
    }
}
