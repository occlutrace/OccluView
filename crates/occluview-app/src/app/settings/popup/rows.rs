//! Settings popup rows: checkbox, slider, deferred commit, and segmented controls.

use eframe::egui;

use crate::i18n::LocaleManager;
use crate::ui::theme;

use super::{ROW_HEIGHT, SettingsAction, keep_focused_visible};

/// Checkbox on a fixed-height row; returns the new value when it changes.
pub(super) fn checkbox_row(
    ui: &mut egui::Ui,
    label: &str,
    hint: Option<String>,
    value: bool,
) -> Option<bool> {
    let mut value = value;
    let mut changed = None;
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let mut response = ui.checkbox(&mut value, label);
            if let Some(hint) = hint {
                response = response.on_hover_text(hint);
            }
            keep_focused_visible(ui, &response);
            if response.changed() {
                changed = Some(value);
            }
        },
    );
    changed
}

/// Width of the numeric value field in a settings slider row in points.
const NUMERIC_VALUE_WIDTH: f32 = 48.0;

/// Space reserved at the end of a settings slider in points.
const SLIDER_END_ROOM: f32 = 10.0;

/// Height of the slider widget row in points.
const SLIDER_ROW_HEIGHT: f32 = 20.0;
/// Step size of the settings slider.
const SLIDER_STEP: f64 = 0.05;
/// Font size of slider row labels in points.
const SLIDER_LABEL_FONT_SIZE: f32 = 11.5;
/// Font size of slider numeric readouts in points.
const SLIDER_READOUT_FONT_SIZE: f32 = 11.0;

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
    let row_width = ui.available_width();
    // Label on its own line so long translations fit.
    let (label_line, _) = ui.allocate_exact_size(
        egui::vec2(row_width, theme::metrics::SPACE_XL),
        egui::Sense::hover(),
    );
    let mut edit = value;
    let slider_response = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = row_width - SLIDER_END_ROOM;
            ui.add_sized(
                [row_width, SLIDER_ROW_HEIGHT],
                egui::Slider::new(&mut edit, range)
                    .show_value(false)
                    .step_by(SLIDER_STEP)
                    .trailing_fill(true),
            )
        })
        .inner;
    crate::ui::accessibility::slider(&slider_response, label, true, f64::from(edit));
    keep_focused_visible(ui, &slider_response);
    let changed = slider_response.changed();
    let pointer_down = slider_response.is_pointer_button_down_on();
    let drag_stopped = slider_response.drag_stopped();
    slider_response.on_hover_text(tooltip);
    if changed || (defer_pointer_commit && drag_stopped) {
        let commit = !defer_pointer_commit || !pointer_down || drag_stopped;
        *action = Some(action_for(edit, commit));
    }

    // Drawn after the slider so the readout follows the thumb in the same frame.
    let readout = egui::Rect::from_min_max(
        egui::pos2(label_line.max.x - NUMERIC_VALUE_WIDTH, label_line.min.y),
        label_line.max,
    );
    let caption = egui::Rect::from_min_max(
        label_line.min,
        egui::pos2(
            readout.min.x - ui.spacing().item_spacing.x,
            label_line.max.y,
        ),
    );
    ui.new_child(
        egui::UiBuilder::new()
            .max_rect(caption)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    )
    .add(egui::Label::new(egui::RichText::new(label).size(SLIDER_LABEL_FONT_SIZE)).truncate())
    .on_hover_text(tooltip);
    ui.new_child(
        egui::UiBuilder::new()
            .max_rect(readout)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    )
    .add(
        egui::Label::new(
            egui::RichText::new(format!(
                "{}{suffix}",
                locale.number_format().decimal(f64::from(edit), 2)
            ))
            .size(SLIDER_READOUT_FONT_SIZE)
            .color(theme::ThemeTokens::from_ui(ui).text_muted()),
        )
        .truncate(),
    );
    ui.add_space(2.0);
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
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                // Right-to-left layout places the first widget on the right, so reverse
                // the options to keep declaration order from left to right.
                for option in options.iter().rev() {
                    let response =
                        ui.selectable_label(current == *option, label_of(*option, locale));
                    keep_focused_visible(ui, &response);
                    if response.clicked() {
                        *action = Some(action_for(*option));
                    }
                }
            });
        },
    );
}
