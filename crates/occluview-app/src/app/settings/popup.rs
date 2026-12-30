//! Settings controls and their UI actions.

use eframe::egui;

use crate::desktop::update_notice::UpdateCheckStatus;
use crate::i18n::message_id;
use crate::i18n::{LocaleManager, MessageId};
use crate::measure::overlay::ruler_line_angle_key;
#[cfg(target_os = "macos")]
use crate::settings::ScrollBehavior;
use crate::settings::{
    RulerLineAngle, SCULPT_SENSITIVITY_MAX, SCULPT_SENSITIVITY_MIN, Settings, ThemePreference,
    UI_SCALE_MAX, UI_SCALE_MIN, UnitDisplay, ViewportBackground,
};
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, ButtonKind, TitleBar};
use crate::ui::toolbar_toggle::{ToolbarToggle, toolbar_toggle};

use rows::{
    SegmentedRow, SliderRow, checkbox_row, segmented_row, slider_f32_row,
    slider_row_deferred_commit,
};

mod language;

mod rows;

mod update;

/// Preferred width of the settings popup in points.
const SETTINGS_POPUP_WIDTH: f32 = 312.0;
/// Width inside the popup frame stroke, in points.
const SETTINGS_POPUP_FRAME_WIDTH: f32 = SETTINGS_POPUP_WIDTH - 2.0;
/// Width of the settings popup content in points.
const SETTINGS_POPUP_INNER_WIDTH: f32 =
    SETTINGS_POPUP_FRAME_WIDTH - theme::metrics::WINDOW_PADDING_PX * 2.0;
/// Fallback screen height used to size the settings scroll area in points.
const SETTINGS_SCROLL_FALLBACK_HEIGHT: f32 = 600.0;
/// Space reserved below the trigger for the settings scroll area in points.
const SETTINGS_SCROLL_TRIGGER_RESERVE: f32 = 130.0;
/// Minimum height of the settings scroll area in points.
const SETTINGS_SCROLL_MIN_HEIGHT: f32 = 120.0;

/// Height of a settings checkbox row in points.
const ROW_HEIGHT: f32 = theme::metrics::WINDOW_CONTROL_HEIGHT_PX;

/// Height of the settings footer buttons in points.
const FOOTER_BUTTON_HEIGHT: f32 = theme::metrics::WINDOW_CONTROL_HEIGHT_PX;

/// Body padding of the settings popup, in points.
const SETTINGS_POPUP_PADDING: i8 = 10;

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

/// Input bundle for one [`settings_popup`] frame.
pub(in crate::app::settings) struct SettingsPopupInput<'a> {
    pub(in crate::app::settings) settings: &'a Settings,
    pub(in crate::app::settings) locale: &'a LocaleManager,
    pub(in crate::app::settings) update_status: &'a UpdateCheckStatus,
    pub(in crate::app::settings) save_error: Option<&'a str>,
    pub(in crate::app::settings) language_save_error: Option<&'a str>,
}

/// Scrollable Settings popup with a fixed width, anchored below `trigger`.
/// Returns at most one `SettingsAction` per frame.
#[expect(
    clippy::too_many_lines,
    reason = "one window is laid out and painted in reading order"
)]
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
    let close_label = locale.tr(message_id!("help-close"));
    let title = locale.tr(message_id!("settings-header"));
    let mut close_requested = false;
    let popup = egui::Popup::from_toggle_button_response(trigger)
        .id(settings_popup_id())
        .sense(theme::SURFACE_SENSE)
        .align(egui::RectAlign::BOTTOM_END)
        .align_alternatives(&[])
        .gap(theme::metrics::SPACE_XS)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(SETTINGS_POPUP_WIDTH)
        .frame(theme::window_frame(theme))
        .show(|ui| {
            let mut action = None;
            ui.set_width(SETTINGS_POPUP_FRAME_WIDTH);
            let bar = TitleBar {
                title: &title,
                icon: Some(AppIcon::Settings),
                close_label: &close_label,
                close_enabled: true,
                drag: None,
                tooltip: None,
            };
            close_requested = theme::title_bar(ui, bar);

            let scroll_budget = ui
                .ctx()
                .input(|input| input.raw.screen_rect)
                .map_or(SETTINGS_SCROLL_FALLBACK_HEIGHT, |rect| {
                    rect.height() - trigger.rect.bottom() - SETTINGS_SCROLL_TRIGGER_RESERVE
                });
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(SETTINGS_POPUP_PADDING))
                .show(ui, |ui| {
                    theme::style_window_body(ui, theme);
                    ui.set_width(SETTINGS_POPUP_INNER_WIDTH);
                    // A floating bar widens over the rows on hover; this one
                    // takes its own room instead.
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                    egui::ScrollArea::vertical()
                        .animated(false)
                        .max_height(scroll_budget.max(SETTINGS_SCROLL_MIN_HEIGHT))
                        // Without this the popup keeps its closed height when a
                        // folded group opens, and the group hides below the edge.
                        .min_scrolled_height(scroll_budget.max(SETTINGS_SCROLL_MIN_HEIGHT))
                        .show(ui, |ui| {
                            // Narrower by the scrollbar once there is one, so
                            // it never cuts the right edge of a row.
                            ui.set_width(ui.available_width().min(SETTINGS_POPUP_INNER_WIDTH));
                            appearance_section(
                                ui,
                                settings,
                                locale,
                                language_save_error,
                                &mut action,
                            );
                            navigation_group(ui, settings, locale, &mut action);
                            more_group(ui, settings, locale, &mut action);
                            updates_section(ui, settings, locale, update_status, &mut action);
                        });
                    if save_error.is_some() {
                        ui.label(
                            egui::RichText::new(locale.tr(message_id!("settings-save-error")))
                                .size(theme::metrics::WINDOW_SECONDARY_PX)
                                .color(theme.danger()),
                        )
                        .on_hover_text(locale.tr(message_id!("settings-save-error-hint")));
                    }
                    footer_actions(ui, locale, &mut action);
                    action
                })
                .inner
        });

    if let Some(popup) = popup {
        crate::ui::accessibility::panel(&popup.response, &title);
        if close_requested {
            egui::Popup::close_id(&trigger.ctx, settings_popup_id());
        }
        popup.inner
    } else {
        None
    }
}

/// Scrolls a newly focused control vertically into view when the settings viewport clips it.
fn keep_focused_visible(ui: &egui::Ui, response: &egui::Response) {
    let clip = ui.clip_rect();
    let clipped = response.rect.top() < clip.top() || response.rect.bottom() > clip.bottom();
    if response.gained_focus() && clipped {
        response.scroll_to_me(Some(egui::Align::Center));
    }
}

/// The settings looked at often: how the window and the model look.
fn appearance_section(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    language_save_error: Option<&str>,
    action: &mut Option<SettingsAction>,
) {
    let theme = theme::ThemeTokens::from_ui(ui);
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
    slider_row_deferred_commit(
        ui,
        locale,
        SliderRow {
            label: &locale.tr(message_id!("settings-scale")),
            value: settings.ui_scale,
            range: UI_SCALE_MIN..=UI_SCALE_MAX,
            suffix: "×",
            tooltip: &locale.tr(message_id!("settings-scale-hint")),
        },
        action,
    );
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
    if let Some(ghost) = checkbox_row(
        ui,
        &locale.tr(message_id!("settings-ghost")),
        Some(locale.tr(message_id!("settings-ghost-hint"))),
        settings.show_cut_ghost,
    ) {
        *action = Some(SettingsAction::SetShowCutGhost(ghost));
    }
    language::language_section(ui, locale, action);
    if language_save_error.is_some() {
        ui.label(
            egui::RichText::new(locale.tr(message_id!("settings-language-save-error")))
                .size(theme::metrics::WINDOW_SECONDARY_PX)
                .color(theme.danger()),
        );
    }
}

/// Camera behaviour, folded away.
fn navigation_group(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
) {
    let label = locale.tr(message_id!("settings-section-scene"));
    if !folded(ui, "navigation", &label, "") {
        return;
    }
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
            range: SCULPT_SENSITIVITY_MIN..=SCULPT_SENSITIVITY_MAX,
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
            range: SCULPT_SENSITIVITY_MIN..=SCULPT_SENSITIVITY_MAX,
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

/// The settings changed once, folded away.
fn more_group(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
) {
    let label = locale.tr(message_id!("settings-section-more"));
    if !folded(ui, "more", &label, "") {
        return;
    }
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
    if let Some(remember) = checkbox_row(
        ui,
        &locale.tr(message_id!("settings-remember-export")),
        Some(locale.tr(message_id!("settings-remember-export-hint"))),
        settings.remember_export_dir,
    ) {
        *action = Some(SettingsAction::SetRememberExportDir(remember));
    }
    if let Some(remember_brush) = checkbox_row(
        ui,
        &locale.tr(message_id!("settings-remember-brush")),
        Some(locale.tr(message_id!("settings-remember-brush-hint"))),
        settings.remember_sculpt_brush,
    ) {
        *action = Some(SettingsAction::SetRememberSculptBrush(remember_brush));
    }
}

/// A row that opens and closes its group; returns whether the group shows.
fn folded(ui: &mut egui::Ui, key: &str, label: &str, value: &str) -> bool {
    let id = egui::Id::new((SETTINGS_PANEL_ID, key));
    let mut open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    let header = theme::disclosure(ui, label, value, open);
    keep_focused_visible(ui, &header);
    if header.clicked() {
        open = !open;
        ui.data_mut(|data| data.insert_temp(id, open));
    }
    open
}

/// Closes a group opened by [`folded`].
fn fold(ui: &egui::Ui, key: &str) {
    let id = egui::Id::new((SETTINGS_PANEL_ID, key));
    ui.data_mut(|data| data.insert_temp(id, false));
}

fn updates_section(
    ui: &mut egui::Ui,
    settings: &Settings,
    locale: &LocaleManager,
    update_status: &UpdateCheckStatus,
    action: &mut Option<SettingsAction>,
) {
    ui.separator();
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
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, FOOTER_BUTTON_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let gap = theme::metrics::WINDOW_ROW_GAP_PX;
            ui.spacing_mut().item_spacing.x = gap;
            let width = (available - gap) * 0.5;
            let shortcuts = theme::window_button_sized(
                ui,
                width,
                Some(AppIcon::Keyboard),
                &locale.tr(message_id!("settings-shortcuts")),
                ButtonKind::Quiet,
                true,
            );
            if shortcuts
                .on_hover_text(locale.tr(message_id!("settings-shortcuts-hint")))
                .clicked()
            {
                *action = Some(SettingsAction::OpenShortcuts);
            }
            let about = theme::window_button_sized(
                ui,
                width,
                Some(AppIcon::Info),
                &locale.tr(message_id!("settings-about")),
                ButtonKind::Quiet,
                true,
            );
            if about.clicked() {
                *action = Some(SettingsAction::OpenAbout);
            }
        },
    );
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
    option.suffix_message()
}

#[cfg(target_os = "macos")]
fn scroll_behavior_key(option: ScrollBehavior) -> MessageId {
    match option {
        ScrollBehavior::Pan => message_id!("settings-scroll-pan"),
        ScrollBehavior::Zoom => message_id!("settings-scroll-zoom"),
    }
}

#[cfg(test)]
mod tests;
