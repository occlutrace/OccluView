//! Settings controls and their UI actions.

#[cfg(target_os = "macos")]
use crate::app_settings::ScrollBehavior;
use crate::app_settings::{
    RulerLineAngle, Settings, ThemePreference, UnitDisplay, ViewportBackground,
};
use crate::desktop::update_notice::UpdateCheckStatus;
use crate::i18n::LocaleManager;
use crate::measure::measure_overlay::ruler_line_angle_key;
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme;
use eframe::egui;

const PANEL_MARGIN: i8 = 12;
const ROW_HEIGHT: f32 = 26.0;
const FOOTER_BUTTON_HEIGHT: f32 = 26.0;
const SETTINGS_PANEL_ID: &str = "settings-popover-v2";

pub(in crate::app) fn settings_popup_id() -> egui::Id {
    egui::Id::new(SETTINGS_PANEL_ID)
}

pub(in crate::app) fn show_settings_toolbar_toggle(
    ui: &mut egui::Ui,
    enabled: bool,
    locale: &LocaleManager,
    compact: bool,
) -> egui::Response {
    crate::measure::measure_overlay::toolbar_toggle(
        ui,
        crate::measure::measure_overlay::ToolbarToggle::new(
            AppIcon::Settings,
            &locale.tr(crate::i18n::message_id!("toolbar-settings-label")),
            enabled,
            egui::Popup::is_id_open(ui.ctx(), settings_popup_id()),
            &locale.tr(crate::i18n::message_id!("toolbar-settings-hint")),
        )
        .compact(compact),
    )
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) enum SettingsAction {
    SetRememberExportDir(bool),
    SetUpdateCheckOnStart(bool),
    SetFrameSceneOnOpen(bool),
    SetDoubleClickFocus(bool),
    SetOrbitSensitivity(f32),
    SetZoomSensitivity(f32),
    #[cfg(target_os = "macos")]
    SetScrollBehavior(ScrollBehavior),
    SetViewportBackground(ViewportBackground),
    SetShowCutGhost(bool),
    SetUnitDisplay(UnitDisplay),
    SetRulerLineAngle(RulerLineAngle),
    SetTheme(ThemePreference),
    SetUiScale {
        value: f32,
        commit: bool,
    },
    SetRememberSculptBrush(bool),
    SetExplicitLanguage(&'static str),
    UseSystemLanguage,
    CheckForUpdates,
    OpenAbout,
    OpenShortcuts,
}

/// Scrollable Settings popup with a fixed width, anchored below `trigger`.
/// Returns at most one `SettingsAction` per frame.
#[expect(
    clippy::too_many_lines,
    reason = "one form mixes appearance, language, files, scene, mesh, and update sections"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "the UI boundary needs settings, locale, and persistence status"
)]
pub(in crate::app) fn settings_popup(
    trigger: &egui::Response,
    settings: &Settings,
    locale: &LocaleManager,
    update_status: &UpdateCheckStatus,
    save_error: Option<&str>,
    language_save_error: Option<&str>,
) -> Option<SettingsAction> {
    let theme = ui_theme::ThemeTokens::from_context(&trigger.ctx);
    let popup = egui::Popup::from_toggle_button_response(trigger)
        .id(settings_popup_id())
        .align(egui::RectAlign::BOTTOM_END)
        .align_alternatives(&[])
        .gap(4.0)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(312.0)
        .frame(
            egui::Frame::new()
                .fill(theme.panel_fill())
                .stroke(egui::Stroke::new(1.0_f32, theme.panel_stroke()))
                .corner_radius(6)
                .shadow(ui_theme::panel_shadow())
                .inner_margin(egui::Margin::same(PANEL_MARGIN)),
        )
        .show(|ui| {
            let mut action = None;
            ui.set_width(286.0);
            panel_header(ui, locale);
            ui.add_space(4.0);

            let scroll_budget = ui
                .ctx()
                .input(|input| input.raw.screen_rect)
                .map_or(600.0, |rect| rect.height() - trigger.rect.bottom() - 130.0);
            egui::ScrollArea::vertical()
                .max_height(scroll_budget.max(200.0))
                .show(ui, |ui| {
                    ui.set_width(286.0);

                    section_label(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-section-appearance")),
                    );
                    segmented_row(
                        ui,
                        locale,
                        &locale.tr(crate::i18n::message_id!("settings-theme")),
                        settings.theme,
                        &ThemePreference::OPTIONS,
                        |option, locale| locale.tr(theme_key(option)),
                        &mut action,
                        SettingsAction::SetTheme,
                    );
                    slider_row_deferred_commit(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-scale")),
                        settings.ui_scale,
                        0.85..=1.5,
                        "×",
                        &locale.tr(crate::i18n::message_id!("settings-scale-hint")),
                        &mut action,
                    );
                    language::language_section(ui, locale, &mut action);
                    if language_save_error.is_some() {
                        ui.label(
                            egui::RichText::new(
                                locale
                                    .text(crate::i18n::message_id!("settings-language-save-error")),
                            )
                            .size(10.5)
                            .color(theme.danger()),
                        );
                    }

                    section_rule(ui);
                    section_label(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-section-files")),
                    );
                    if let Some(remember) = checkbox_row(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-remember-export")),
                        Some(locale.tr(crate::i18n::message_id!(
                            "settings-remember-export-hint"
                        ))),
                        settings.remember_export_dir,
                    ) {
                        action = Some(SettingsAction::SetRememberExportDir(remember));
                    }
                    section_rule(ui);
                    section_label(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-section-scene")),
                    );
                    segmented_row(
                        ui,
                        locale,
                        &locale.tr(crate::i18n::message_id!("settings-background")),
                        settings.viewport_background,
                        &ViewportBackground::OPTIONS,
                        |option, locale| locale.tr(background_key(option)),
                        &mut action,
                        SettingsAction::SetViewportBackground,
                    );
                    if let Some(ghost) = checkbox_row(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-ghost")),
                        Some(locale.tr(crate::i18n::message_id!("settings-ghost-hint"))),
                        settings.show_cut_ghost,
                    ) {
                        action = Some(SettingsAction::SetShowCutGhost(ghost));
                    }
                    segmented_row(
                        ui,
                        locale,
                        &locale.tr(crate::i18n::message_id!("settings-measurements")),
                        settings.unit_display,
                        &UnitDisplay::OPTIONS,
                        |option, _locale| option.label().to_owned(),
                        &mut action,
                        SettingsAction::SetUnitDisplay,
                    );
                    segmented_row(
                        ui,
                        locale,
                        &locale.tr(crate::i18n::message_id!("measure-line-angle")),
                        settings.ruler_line_angle,
                        &RulerLineAngle::OPTIONS,
                        |option, locale| locale.tr(ruler_line_angle_key(option)),
                        &mut action,
                        SettingsAction::SetRulerLineAngle,
                    );
                    if let Some(frame_on_open) = checkbox_row(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-frame-on-open")),
                        Some(locale.tr(crate::i18n::message_id!(
                            "settings-frame-on-open-hint"
                        ))),
                        settings.frame_scene_on_open,
                    ) {
                        action = Some(SettingsAction::SetFrameSceneOnOpen(frame_on_open));
                    }
                    if let Some(double_click_focus) = checkbox_row(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-double-click")),
                        Some(locale.tr(crate::i18n::message_id!(
                            "settings-double-click-hint"
                        ))),
                        settings.double_click_resets_camera,
                    ) {
                        action = Some(SettingsAction::SetDoubleClickFocus(double_click_focus));
                    }
                    slider_f32_row(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-orbit")),
                        settings.orbit_sensitivity,
                        0.25..=4.0,
                        "×",
                        &locale.tr(crate::i18n::message_id!("settings-orbit-hint")),
                        &mut action,
                        SettingsAction::SetOrbitSensitivity,
                    );
                    slider_f32_row(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-zoom")),
                        settings.zoom_sensitivity,
                        0.25..=4.0,
                        "×",
                        &locale.tr(crate::i18n::message_id!("settings-zoom-hint")),
                        &mut action,
                        SettingsAction::SetZoomSensitivity,
                    );
                    #[cfg(target_os = "macos")]
                    segmented_row(
                        ui,
                        locale,
                        &locale.tr(crate::i18n::message_id!("settings-scroll")),
                        settings.scroll_behavior,
                        &ScrollBehavior::OPTIONS,
                        |option, locale| locale.tr(scroll_behavior_key(option)),
                        &mut action,
                        SettingsAction::SetScrollBehavior,
                    );

                    section_rule(ui);
                    section_label(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-section-mesh")),
                    );
                    if let Some(remember_brush) = checkbox_row(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-remember-brush")),
                        Some(locale.tr(crate::i18n::message_id!(
                            "settings-remember-brush-hint"
                        ))),
                        settings.remember_sculpt_brush,
                    ) {
                        action = Some(SettingsAction::SetRememberSculptBrush(remember_brush));
                    }

                    section_rule(ui);
                    section_label(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-section-updates")),
                    );
                    if let Some(check_on_start) = checkbox_row(
                        ui,
                        &locale.tr(crate::i18n::message_id!("settings-check-auto")),
                        None,
                        settings.update_check_on_start,
                    ) {
                        action = Some(SettingsAction::SetUpdateCheckOnStart(check_on_start));
                    }
                    update::update_row(ui, update_status, locale, &mut action);
                });

            if save_error.is_some() {
                ui.label(
                    egui::RichText::new(locale.tr(crate::i18n::message_id!("settings-save-error")))
                        .size(10.5)
                        .color(theme.danger()),
                )
                .on_hover_text(locale.tr(crate::i18n::message_id!("settings-save-error-hint")));
            }

            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);
            let button_width = (ui.available_width() - 6.0) * 0.5;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if ui
                    .add_sized(
                        [button_width, FOOTER_BUTTON_HEIGHT],
                        egui::Button::new(
                            locale.tr(crate::i18n::message_id!("settings-shortcuts")),
                        ),
                    )
                    .on_hover_text(locale.tr(crate::i18n::message_id!("settings-shortcuts-hint")))
                    .clicked()
                {
                    action = Some(SettingsAction::OpenShortcuts);
                }
                if ui
                    .add_sized(
                        [button_width, FOOTER_BUTTON_HEIGHT],
                        egui::Button::new(locale.tr(crate::i18n::message_id!("settings-about"))),
                    )
                    .clicked()
                {
                    action = Some(SettingsAction::OpenAbout);
                }
            });
            action
        });

    if let Some(popup) = popup {
        let label = locale.tr(crate::i18n::message_id!("settings-header"));
        crate::ui::accessibility::panel(&popup.response, &label);
        popup.inner
    } else {
        None
    }
}

fn panel_header(ui: &mut egui::Ui, locale: &LocaleManager) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (icon_rect, _) =
                ui.allocate_exact_size(egui::vec2(17.0, 17.0), egui::Sense::hover());
            crate::ui::icons::paint(
                ui.painter(),
                icon_rect,
                AppIcon::Settings,
                ui_theme::ThemeTokens::from_ui(ui).text(),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(locale.tr(crate::i18n::message_id!("settings-header")))
                    .size(14.0)
                    .strong()
                    .color(ui_theme::ThemeTokens::from_ui(ui).text()),
            );
        },
    );
}

fn section_label(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .size(10.5)
            .strong()
            .color(ui_theme::ThemeTokens::from_ui(ui).text_muted()),
    );
}

fn section_rule(ui: &mut egui::Ui) {
    ui.add_space(1.0);
    ui.separator();
    ui.add_space(1.0);
}

/// Checkbox on a fixed-height row; returns the new value when it changes.
fn checkbox_row(ui: &mut egui::Ui, label: &str, hint: Option<String>, value: bool) -> Option<bool> {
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
    reason = "label, value, range, suffix, tooltip, action slot, and setter describe one row"
)]
fn slider_f32_row(
    ui: &mut egui::Ui,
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
        action,
        false,
        |value, _commit| action_for(value),
    );
}

/// Preview UI scale during drag; persist after release so widgets stay stable.
#[expect(
    clippy::too_many_arguments,
    reason = "label, value, range, suffix, tooltip, action slot, and setter describe one row"
)]
fn slider_row_deferred_commit(
    ui: &mut egui::Ui,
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
        action,
        true,
        |value, commit| SettingsAction::SetUiScale { value, commit },
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "a row needs its label, value, range, suffix, tooltip, action slot, commit policy, and setter"
)]
fn slider_f32_row_inner(
    ui: &mut egui::Ui,
    label: &str,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    tooltip: &str,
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
            egui::RichText::new(format!("{edit:.2}{suffix}"))
                .size(11.0)
                .color(ui_theme::ThemeTokens::from_ui(ui).text_muted()),
        )
        .truncate(),
    );
    ui.add_space(2.0);
}

fn background_key(option: ViewportBackground) -> crate::i18n::MessageId {
    match option {
        ViewportBackground::Gray => crate::i18n::message_id!("settings-bg-gray"),
        ViewportBackground::White => crate::i18n::message_id!("settings-bg-white"),
        ViewportBackground::Dark => crate::i18n::message_id!("settings-bg-dark"),
    }
}

fn theme_key(option: ThemePreference) -> crate::i18n::MessageId {
    match option {
        ThemePreference::Light => crate::i18n::message_id!("settings-theme-light"),
        ThemePreference::Dark => crate::i18n::message_id!("settings-theme-dark"),
    }
}

#[cfg(target_os = "macos")]
fn scroll_behavior_key(option: ScrollBehavior) -> crate::i18n::MessageId {
    match option {
        ScrollBehavior::Pan => crate::i18n::message_id!("settings-scroll-pan"),
        ScrollBehavior::Zoom => crate::i18n::message_id!("settings-scroll-zoom"),
    }
}

/// Label plus right-aligned enum selector.
#[expect(
    clippy::too_many_arguments,
    reason = "a row needs its label, current option, option list, labeler, action slot, and setter"
)]
fn segmented_row<T: Copy + PartialEq>(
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

mod language;
mod update;

#[cfg(test)]
mod language_shots;
