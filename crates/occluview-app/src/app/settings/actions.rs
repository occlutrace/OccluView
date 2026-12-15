//! Applies the action chosen in the settings popup, including the dialogs it opens.

use eframe::egui;

use super::popup::{settings_popup, settings_popup_id, SettingsAction};
use crate::app::information_dialog::InformationDialog;
use crate::app::SceneContext;

impl SceneContext<'_> {
    /// Show the settings popup and apply the chosen action.
    pub(in crate::app) fn show_settings_popup(&mut self, trigger: &egui::Response) {
        let Some(action) = settings_popup(
            trigger,
            &self.persistence.settings,
            &self.ui.locale,
            self.persistence.update_notice.check_status(),
            self.persistence.settings_persistence.error(),
            self.persistence.language_persistence.error(),
        ) else {
            return;
        };

        match action {
            SettingsAction::SetRememberExportDir(remember) => {
                self.persistence
                    .settings
                    .set_remember_export_dir(remember, self.persistence.last_export_dir.as_deref());
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetUpdateCheckOnStart(enabled) => {
                self.persistence.settings.update_check_on_start = enabled;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetFrameSceneOnOpen(enabled) => {
                self.persistence.settings.frame_scene_on_open = enabled;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetDoubleClickFocus(enabled) => {
                self.persistence.settings.double_click_resets_camera = enabled;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetOrbitSensitivity(value) => {
                self.persistence.settings.orbit_sensitivity = value;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetZoomSensitivity(value) => {
                self.persistence.settings.zoom_sensitivity = value;
                self.persistence.settings_persistence.mark_dirty();
            }
            #[cfg(target_os = "macos")]
            SettingsAction::SetScrollBehavior(behavior) => {
                self.persistence.settings.scroll_behavior = behavior;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetViewportBackground(background) => {
                self.persistence.settings.viewport_background = background;
                self.ui.render_preferences_changed = true;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetShowCutGhost(enabled) => {
                self.persistence.settings.show_cut_ghost = enabled;
                self.ui.render_preferences_changed = true;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetUnitDisplay(unit) => {
                self.persistence.settings.unit_display = unit;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetRulerLineAngle(angle) => {
                self.persistence.settings.ruler_line_angle = angle;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetTheme(theme) => {
                self.persistence.settings.theme = theme;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::SetUiScale { value, commit } => {
                self.persistence.settings.ui_scale = value;
                if commit {
                    self.persistence.settings_persistence.mark_dirty();
                }
            }
            SettingsAction::SetRememberSculptBrush(enabled) => {
                self.persistence.settings.remember_sculpt_brush = enabled;
                self.persistence.settings_persistence.mark_dirty();
            }
            SettingsAction::CheckForUpdates => {
                self.persistence.update_notice.request_check(&trigger.ctx);
            }
            SettingsAction::SetExplicitLanguage(tag) => {
                self.ui
                    .locale
                    .set_preference(crate::i18n::preference::UiLanguagePreference::Explicit(tag));
                self.mark_language_changed();
            }
            SettingsAction::UseSystemLanguage => {
                self.ui
                    .locale
                    .use_system_language(&crate::i18n::os::SystemLocaleSource);
                self.mark_language_changed();
            }
            SettingsAction::OpenAbout => {
                egui::Popup::close_id(&trigger.ctx, settings_popup_id());
                self.ui.information_dialog = InformationDialog::About;
            }
            SettingsAction::OpenShortcuts => {
                egui::Popup::close_id(&trigger.ctx, settings_popup_id());
                self.ui.information_dialog = InformationDialog::KeyboardMouse;
            }
        }
    }

    fn mark_language_changed(&mut self) {
        self.persistence.language_persistence.mark_dirty();
        // Send the localized native title on the next frame.
        self.ui.native_title_sent = false;
    }
}

#[cfg(test)]
mod tests;
