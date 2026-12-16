//! Settings controls and their UI actions.

use eframe::egui;

use crate::desktop::update_notice::UpdateCheckStatus;
use crate::i18n::message_id;
use crate::i18n::{LocaleManager, MessageId};
use crate::measure::overlay::ruler_line_angle_key;
#[cfg(target_os = "macos")]
use crate::settings::ScrollBehavior;
use crate::settings::{RulerLineAngle, Settings, ThemePreference, UnitDisplay, ViewportBackground};
use crate::ui::icons::AppIcon;
use crate::ui::theme;
use crate::ui::toolbar_toggle::{ToolbarToggle, toolbar_toggle};

use rows::{
    SegmentedRow, SliderRow, checkbox_row, segmented_row, slider_f32_row,
    slider_row_deferred_commit,
};

mod language;

mod rows;

mod update;

#[cfg(test)]
mod language_shots;

const PANEL_MARGIN: i8 = 12;

/// Gap between the settings popup and its toggle in points.
const SETTINGS_POPUP_GAP: f32 = 4.0;
/// Preferred width of the settings popup in points.
const SETTINGS_POPUP_WIDTH: f32 = 312.0;
/// Width of the settings popup content in points.
const SETTINGS_POPUP_INNER_WIDTH: f32 = 286.0;
/// Corner radius of the settings popup frame in points.
const SETTINGS_POPUP_CORNER_RADIUS: u8 = 6;
/// Vertical spacing between settings popup sections in points.
const SETTINGS_CONTENT_SPACING: f32 = 4.0;
/// Fallback screen height used to size the settings scroll area in points.
const SETTINGS_SCROLL_FALLBACK_HEIGHT: f32 = 600.0;
/// Space reserved below the trigger for the settings scroll area in points.
const SETTINGS_SCROLL_TRIGGER_RESERVE: f32 = 130.0;
/// Minimum height of the settings scroll area in points.
const SETTINGS_SCROLL_MIN_HEIGHT: f32 = 200.0;
/// Font size of settings notes and section labels in points.
const SETTINGS_NOTE_FONT_SIZE: f32 = 10.5;
/// Minimum UI scale in the settings slider.
const SETTINGS_UI_SCALE_MIN: f32 = 0.85;
/// Maximum UI scale in the settings slider.
const SETTINGS_UI_SCALE_MAX: f32 = 1.5;
/// Minimum sensitivity in settings sliders.
const SETTINGS_SENSITIVITY_MIN: f32 = 0.25;
/// Maximum sensitivity in settings sliders.
const SETTINGS_SENSITIVITY_MAX: f32 = 4.0;
/// Gap between the footer buttons in points.
const SETTINGS_FOOTER_GAP: f32 = 6.0;
/// Height of the settings popup header row in points.
const SETTINGS_HEADER_HEIGHT: f32 = 22.0;
/// Size of the settings popup header icon in points.
const SETTINGS_HEADER_ICON_SIZE: f32 = 17.0;
/// Font size of the settings popup header title in points.
const SETTINGS_HEADER_TITLE_FONT_SIZE: f32 = 14.0;

const ROW_HEIGHT: f32 = 26.0;

const FOOTER_BUTTON_HEIGHT: f32 = 26.0;

const SETTINGS_PANEL_ID: &str = "settings-popover-v2";

/// The egui id of the settings popup, shared by its toggle and close calls.
pub(in crate::app) fn settings_popup_id() -> egui::Id {
    egui::Id::new(SETTINGS_PANEL_ID)
}

/// Toolbar button that opens the settings popup and reflects its open state.
pub(in crate::app) fn show_settings_toolbar_toggle(
    ui: &mut egui::Ui,
    enabled: bool,
    locale: &LocaleManager,
    compact: bool,
) -> egui::Response {
    toolbar_toggle(
        ui,
        ToolbarToggle::new(
            AppIcon::Settings,
            &locale.tr(message_id!("toolbar-settings-label")),
            enabled,
            egui::Popup::is_id_open(ui.ctx(), settings_popup_id()),
            &locale.tr(message_id!("toolbar-settings-hint")),
        )
        .compact(compact),
    )
}

/// Action chosen in the settings popup, applied by `settings::actions`.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app::settings) enum SettingsAction {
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
pub(in crate::app::settings) struct SettingsPopupInput<'a> {
    pub(in crate::app::settings) settings: &'a Settings,
    pub(in crate::app::settings) locale: &'a LocaleManager,
    pub(in crate::app::settings) update_status: &'a UpdateCheckStatus,
    pub(in crate::app::settings) save_error: Option<&'a str>,
    pub(in crate::app::settings) language_save_error: Option<&'a str>,
}

pub(in crate::app::settings) fn settings_popup(
    trigger: &egui::Response,
    input: SettingsPopupInput<'_>,
) -> Option<SettingsAction> {
    let SettingsPopupInput {
        settings,
        locale,
        update_status,
        save_error,
        language_save_error,
    } = input;
    let theme = theme::ThemeTokens::from_context(&trigger.ctx);
    let popup = egui::Popup::from_toggle_button_response(trigger)
        .id(settings_popup_id())
        .align(egui::RectAlign::BOTTOM_END)
        .align_alternatives(&[])
        .gap(SETTINGS_POPUP_GAP)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(SETTINGS_POPUP_WIDTH)
        .frame(
            egui::Frame::new()
                .fill(theme.panel_fill())
                .stroke(egui::Stroke::new(1.0_f32, theme.panel_stroke()))
                .corner_radius(SETTINGS_POPUP_CORNER_RADIUS)
                .shadow(theme::panel_shadow())
                .inner_margin(egui::Margin::same(PANEL_MARGIN)),
        )
        .show(|ui| {
            let mut action = None;
            ui.set_width(SETTINGS_POPUP_INNER_WIDTH);
            panel_header(ui, locale);
            ui.add_space(SETTINGS_CONTENT_SPACING);

            let scroll_budget = ui
                .ctx()
                .input(|input| input.raw.screen_rect)
                .map_or(SETTINGS_SCROLL_FALLBACK_HEIGHT, |rect| {
                    rect.height() - trigger.rect.bottom() - SETTINGS_SCROLL_TRIGGER_RESERVE
                });
            egui::ScrollArea::vertical()
                .max_height(scroll_budget.max(SETTINGS_SCROLL_MIN_HEIGHT))
                .show(ui, |ui| {
                    ui.set_width(SETTINGS_POPUP_INNER_WIDTH);

                    appearance_section(ui, settings, locale, language_save_error, &mut action);
                    files_section(ui, settings, locale, &mut action);
                    scene_section(ui, settings, locale, &mut action);
                    mesh_section(ui, settings, locale, &mut action);
                    updates_section(ui, settings, locale, update_status, &mut action);
                });

            if save_error.is_some() {
                ui.label(
                    egui::RichText::new(locale.tr(message_id!("settings-save-error")))
                        .size(SETTINGS_NOTE_FONT_SIZE)
                        .color(theme.danger()),
                )
                .on_hover_text(locale.tr(message_id!("settings-save-error-hint")));
            }

            footer_actions(ui, locale, &mut action);
            action
        });

    if let Some(popup) = popup {
        let label = locale.tr(message_id!("settings-header"));
        crate::ui::accessibility::panel(&popup.response, &label);
        popup.inner
    } else {
        None
    }
}

fn appearance_section(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    language_save_error: Option<&str>,
    action: &mut Option<SettingsAction>,
) {
    let theme = theme::ThemeTokens::from_ui(ui);
    section_label(ui, &locale.tr(message_id!("settings-section-appearance")));
    segmented_row(
        ui,
        locale,
        SegmentedRow {
            label: &locale.tr(message_id!("settings-theme")),
            current: settings.theme,
            options: &ThemePreference::OPTIONS,
            label_of: |option: ThemePreference, locale: &LocaleManager| {
                locale.tr(theme_key(option))
            },
        },
        action,
        SettingsAction::SetTheme,
    );
    slider_row_deferred_commit(
        ui,
        locale,
        SliderRow {
            label: &locale.tr(message_id!("settings-scale")),
            value: settings.ui_scale,
            range: SETTINGS_UI_SCALE_MIN..=SETTINGS_UI_SCALE_MAX,
            suffix: "×",
            tooltip: &locale.tr(message_id!("settings-scale-hint")),
        },
        action,
    );
    language::language_section(ui, locale, action);
    if language_save_error.is_some() {
        ui.label(
            egui::RichText::new(locale.tr(message_id!("settings-language-save-error")))
                .size(SETTINGS_NOTE_FONT_SIZE)
                .color(theme.danger()),
        );
    }
}

fn files_section(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
) {
    section_rule(ui);
    section_label(ui, &locale.tr(message_id!("settings-section-files")));
    if let Some(remember) = checkbox_row(
        ui,
        &locale.tr(message_id!("settings-remember-export")),
        Some(locale.tr(message_id!("settings-remember-export-hint"))),
        settings.remember_export_dir,
    ) {
        *action = Some(SettingsAction::SetRememberExportDir(remember));
    }
}

fn scene_section(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
) {
    section_rule(ui);
    section_label(ui, &locale.tr(message_id!("settings-section-scene")));
    segmented_row(
        ui,
        locale,
        SegmentedRow {
            label: &locale.tr(message_id!("settings-background")),
            current: settings.viewport_background,
            options: &ViewportBackground::OPTIONS,
            label_of: |option: ViewportBackground, locale: &LocaleManager| {
                locale.tr(background_key(option))
            },
        },
        action,
        SettingsAction::SetViewportBackground,
    );
    if let Some(ghost) = checkbox_row(
        ui,
        &locale.tr(message_id!("settings-ghost")),
        Some(locale.tr(message_id!("settings-ghost-hint"))),
        settings.show_cut_ghost,
    ) {
        *action = Some(SettingsAction::SetShowCutGhost(ghost));
    }
    segmented_row(
        ui,
        locale,
        SegmentedRow {
            label: &locale.tr(message_id!("settings-measurements")),
            current: settings.unit_display,
            options: &UnitDisplay::OPTIONS,
            label_of: |option: UnitDisplay, locale: &LocaleManager| locale.tr(unit_key(option)),
        },
        action,
        SettingsAction::SetUnitDisplay,
    );
    segmented_row(
        ui,
        locale,
        SegmentedRow {
            label: &locale.tr(message_id!("measure-line-angle")),
            current: settings.ruler_line_angle,
            options: &RulerLineAngle::OPTIONS,
            label_of: |option: RulerLineAngle, locale: &LocaleManager| {
                locale.tr(ruler_line_angle_key(option))
            },
        },
        action,
        SettingsAction::SetRulerLineAngle,
    );
    scene_camera_rows(ui, settings, locale, action);
}

fn scene_camera_rows(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
) {
    if let Some(frame_on_open) = checkbox_row(
        ui,
        &locale.tr(message_id!("settings-frame-on-open")),
        Some(locale.tr(message_id!("settings-frame-on-open-hint"))),
        settings.frame_scene_on_open,
    ) {
        *action = Some(SettingsAction::SetFrameSceneOnOpen(frame_on_open));
    }
    if let Some(double_click_focus) = checkbox_row(
        ui,
        &locale.tr(message_id!("settings-double-click")),
        Some(locale.tr(message_id!("settings-double-click-hint"))),
        settings.double_click_resets_camera,
    ) {
        *action = Some(SettingsAction::SetDoubleClickFocus(double_click_focus));
    }
    slider_f32_row(
        ui,
        locale,
        SliderRow {
            label: &locale.tr(message_id!("settings-orbit")),
            value: settings.orbit_sensitivity,
            range: SETTINGS_SENSITIVITY_MIN..=SETTINGS_SENSITIVITY_MAX,
            suffix: "×",
            tooltip: &locale.tr(message_id!("settings-orbit-hint")),
        },
        action,
        SettingsAction::SetOrbitSensitivity,
    );
    slider_f32_row(
        ui,
        locale,
        SliderRow {
            label: &locale.tr(message_id!("settings-zoom")),
            value: settings.zoom_sensitivity,
            range: SETTINGS_SENSITIVITY_MIN..=SETTINGS_SENSITIVITY_MAX,
            suffix: "×",
            tooltip: &locale.tr(message_id!("settings-zoom-hint")),
        },
        action,
        SettingsAction::SetZoomSensitivity,
    );
    #[cfg(target_os = "macos")]
    segmented_row(
        ui,
        locale,
        SegmentedRow {
            label: &locale.tr(message_id!("settings-scroll")),
            current: settings.scroll_behavior,
            options: &ScrollBehavior::OPTIONS,
            label_of: |option: ScrollBehavior, locale: &LocaleManager| {
                locale.tr(scroll_behavior_key(option))
            },
        },
        action,
        SettingsAction::SetScrollBehavior,
    );
}

fn mesh_section(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
) {
    section_rule(ui);
    section_label(ui, &locale.tr(message_id!("settings-section-mesh")));
    if let Some(remember_brush) = checkbox_row(
        ui,
        &locale.tr(message_id!("settings-remember-brush")),
        Some(locale.tr(message_id!("settings-remember-brush-hint"))),
        settings.remember_sculpt_brush,
    ) {
        *action = Some(SettingsAction::SetRememberSculptBrush(remember_brush));
    }
}

fn updates_section(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    update_status: &UpdateCheckStatus,
    action: &mut Option<SettingsAction>,
) {
    section_rule(ui);
    section_label(ui, &locale.tr(message_id!("settings-section-updates")));
    if let Some(check_on_start) = checkbox_row(
        ui,
        &locale.tr(message_id!("settings-check-auto")),
        None,
        settings.update_check_on_start,
    ) {
        *action = Some(SettingsAction::SetUpdateCheckOnStart(check_on_start));
    }
    update::update_row(ui, update_status, locale, action);
}

fn footer_actions(ui: &mut egui::Ui, locale: &LocaleManager, action: &mut Option<SettingsAction>) {
    ui.add_space(2.0);
    ui.separator();
    ui.add_space(2.0);
    let button_width = (ui.available_width() - SETTINGS_FOOTER_GAP) * 0.5;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SETTINGS_FOOTER_GAP;
        if ui
            .add_sized(
                [button_width, FOOTER_BUTTON_HEIGHT],
                egui::Button::new(locale.tr(message_id!("settings-shortcuts"))),
            )
            .on_hover_text(locale.tr(message_id!("settings-shortcuts-hint")))
            .clicked()
        {
            *action = Some(SettingsAction::OpenShortcuts);
        }
        if ui
            .add_sized(
                [button_width, FOOTER_BUTTON_HEIGHT],
                egui::Button::new(locale.tr(message_id!("settings-about"))),
            )
            .clicked()
        {
            *action = Some(SettingsAction::OpenAbout);
        }
    });
}

fn panel_header(ui: &mut egui::Ui, locale: &LocaleManager) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), SETTINGS_HEADER_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (icon_rect, _) = ui.allocate_exact_size(
                egui::vec2(SETTINGS_HEADER_ICON_SIZE, SETTINGS_HEADER_ICON_SIZE),
                egui::Sense::hover(),
            );
            crate::ui::icons::paint(
                ui.painter(),
                icon_rect,
                AppIcon::Settings,
                theme::ThemeTokens::from_ui(ui).text(),
            );
            ui.add_space(SETTINGS_CONTENT_SPACING);
            ui.label(
                egui::RichText::new(locale.tr(message_id!("settings-header")))
                    .size(SETTINGS_HEADER_TITLE_FONT_SIZE)
                    .strong()
                    .color(theme::ThemeTokens::from_ui(ui).text()),
            );
        },
    );
}

fn section_label(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .size(SETTINGS_NOTE_FONT_SIZE)
            .strong()
            .color(theme::ThemeTokens::from_ui(ui).text_muted()),
    );
}

fn section_rule(ui: &mut egui::Ui) {
    ui.add_space(1.0);
    ui.separator();
    ui.add_space(1.0);
}

fn background_key(option: ViewportBackground) -> MessageId {
    match option {
        ViewportBackground::Gray => message_id!("settings-bg-gray"),
        ViewportBackground::White => message_id!("settings-bg-white"),
        ViewportBackground::Dark => message_id!("settings-bg-dark"),
    }
}

fn theme_key(option: ThemePreference) -> MessageId {
    match option {
        ThemePreference::Light => message_id!("settings-theme-light"),
        ThemePreference::Dark => message_id!("settings-theme-dark"),
    }
}

fn unit_key(option: UnitDisplay) -> MessageId {
    match option {
        UnitDisplay::Millimeters => message_id!("unit-mm-suffix"),
        UnitDisplay::Inches => message_id!("unit-inches-suffix"),
    }
}

#[cfg(target_os = "macos")]
fn scroll_behavior_key(option: ScrollBehavior) -> MessageId {
    match option {
        ScrollBehavior::Pan => message_id!("settings-scroll-pan"),
        ScrollBehavior::Zoom => message_id!("settings-scroll-zoom"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::preference::UiLanguagePreference;

    #[test]
    fn unit_option_labels_follow_the_active_catalog() {
        let mut locale = LocaleManager::for_tests();
        locale.set_preference(UiLanguagePreference::Explicit("ru"));
        assert_eq!(locale.tr(unit_key(UnitDisplay::Millimeters)), "мм");
        assert_eq!(locale.tr(unit_key(UnitDisplay::Inches)), "дюйм");
    }
}
