use eframe::egui;

use crate::i18n::LocaleManager;
use crate::ui::theme;

use super::{SettingsAction, ROW_HEIGHT};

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
            if response.changed() {
                changed = Some(value);
            }
        },
    );
    changed
}

const NUMERIC_VALUE_WIDTH: f32 = 48.0;

const SLIDER_END_ROOM: f32 = 10.0;

const NUMERIC_LABEL_HEIGHT: f32 = 16.0;

/// Numeric slider row with immediate preview.
#[expect(
    clippy::too_many_arguments,
    reason = "label, value, range, suffix, tooltip, locale, action slot, and setter describe one row"
)]
pub(super) fn slider_f32_row(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    label: &str,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    tooltip: &str,
    action: &mut Option<SettingsAction>,
    action_for: fn(f32) -> SettingsAction,
) {
    slider_f32_row_inner(
        ui,
        label,
        value,
        range,
        suffix,
        tooltip,
        locale,
        action,
        false,
        |value, _commit| action_for(value),
    );
}

/// Collect UI scale changes while dragging and mark them for persistence only on release.
#[expect(
    clippy::too_many_arguments,
    reason = "label, value, range, suffix, tooltip, locale, action slot, and setter describe one row"
)]
pub(super) fn slider_row_deferred_commit(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    label: &str,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    tooltip: &str,
    action: &mut Option<SettingsAction>,
) {
    slider_f32_row_inner(
        ui,
        label,
        value,
        range,
        suffix,
        tooltip,
        locale,
        action,
        true,
        |value, commit| SettingsAction::SetUiScale { value, commit },
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "a row needs its label, value, range, suffix, tooltip, locale, action slot, commit policy, and setter"
)]
fn slider_f32_row_inner(
    ui: &mut egui::Ui,
    label: &str,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    tooltip: &str,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
    defer_pointer_commit: bool,
    action_for: impl Fn(f32, bool) -> SettingsAction,
) {
    let row_width = ui.available_width();
    // Label on its own line so long translations fit.
    let (label_line, _) = ui.allocate_exact_size(
        egui::vec2(row_width, NUMERIC_LABEL_HEIGHT),
        egui::Sense::hover(),
    );
    let mut edit = value;
    let slider_response = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = row_width - SLIDER_END_ROOM;
            ui.add_sized(
                [row_width, 20.0],
                egui::Slider::new(&mut edit, range)
                    .show_value(false)
                    .step_by(0.05)
                    .trailing_fill(true),
            )
        })
        .inner;
    crate::ui::accessibility::slider(&slider_response, label, true, f64::from(edit));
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
    .add(egui::Label::new(egui::RichText::new(label).size(11.5)).truncate())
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
            .size(11.0)
            .color(theme::ThemeTokens::from_ui(ui).text_muted()),
        )
        .truncate(),
    );
    ui.add_space(2.0);
}

/// Label plus right-aligned enum selector.
#[expect(
    clippy::too_many_arguments,
    reason = "a row needs its label, current option, option list, labeler, action slot, and setter"
)]
pub(super) fn segmented_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    label: &str,
    current: T,
    options: &[T],
    label_of: impl Fn(T, &LocaleManager) -> String,
    action: &mut Option<SettingsAction>,
    action_for: fn(T) -> SettingsAction,
) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                // Right-to-left layout places the first widget on the right, so reverse
                // the options to keep declaration order from left to right.
                for option in options.iter().rev() {
                    if ui
                        .selectable_label(current == *option, label_of(*option, locale))
                        .clicked()
                    {
                        *action = Some(action_for(*option));
                    }
                }
            });
        },
    );
}
