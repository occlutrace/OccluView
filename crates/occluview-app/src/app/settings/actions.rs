//! Applies the action chosen in the settings popup, including the dialogs it opens.

use eframe::egui;

use super::popup::{SettingsAction, SettingsPopupInput, settings_popup, settings_popup_id};
use crate::app::SceneContext;
use crate::app::information_dialog::InformationDialog;

impl SceneContext<'_> {
    /// Show the settings popup and apply the chosen action.
    pub(in crate::app) fn show_settings_popup(&mut self, trigger: &egui::Response) {
        let Some(action) = settings_popup(
            trigger,
            SettingsPopupInput {
                settings: &self.persistence.settings,
                locale: &self.ui.locale,
                update_status: self.persistence.update_notice.check_status(),
                save_error: self.persistence.settings_persistence.error(),
                language_save_error: self.persistence.language_persistence.error(),
            },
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
                self.update_persisted_setting(|settings| settings.update_check_on_start = enabled);
            }
            SettingsAction::SetFrameSceneOnOpen(enabled) => {
                self.update_persisted_setting(|settings| settings.frame_scene_on_open = enabled);
            }
            SettingsAction::SetDoubleClickFocus(enabled) => {
                self.update_persisted_setting(|settings| {
                    settings.double_click_resets_camera = enabled;
                });
            }
            SettingsAction::SetOrbitSensitivity(value) => {
                self.update_persisted_setting(|settings| settings.orbit_sensitivity = value);
            }
            SettingsAction::SetZoomSensitivity(value) => {
                self.update_persisted_setting(|settings| settings.zoom_sensitivity = value);
            }
            #[cfg(target_os = "macos")]
            SettingsAction::SetScrollBehavior(behavior) => {
                self.update_persisted_setting(|settings| settings.scroll_behavior = behavior);
            }
            SettingsAction::SetViewportBackground(background) => {
                self.update_render_preference(|settings| {
                    settings.viewport_background = background;
                });
            }
            SettingsAction::SetShowCutGhost(enabled) => {
                self.update_render_preference(|settings| settings.show_cut_ghost = enabled);
            }
            SettingsAction::SetUnitDisplay(unit) => {
                self.update_persisted_setting(|settings| settings.unit_display = unit);
            }
            SettingsAction::SetRulerLineAngle(angle) => {
                self.update_persisted_setting(|settings| settings.ruler_line_angle = angle);
            }
            SettingsAction::SetTheme(theme) => {
                self.update_persisted_setting(|settings| settings.theme = theme);
            }
            SettingsAction::SetUiScale { value, commit } => {
                self.persistence.settings.ui_scale = value;
                if commit {
                    self.persistence.settings_persistence.mark_dirty();
                }
            }
            SettingsAction::SetRememberSculptBrush(enabled) => {
                self.update_persisted_setting(|settings| settings.remember_sculpt_brush = enabled);
            }
            SettingsAction::CheckForUpdates => {
                self.persistence.update_notice.request_check(&trigger.ctx);
            }
            SettingsAction::SetExplicitLanguage(tag) => self.set_explicit_language(tag),
            SettingsAction::UseSystemLanguage => self.use_system_language(),
            SettingsAction::OpenAbout => {
                close_settings_popup(trigger);
                self.ui.information_dialog = InformationDialog::About;
            }
            SettingsAction::OpenShortcuts => {
                close_settings_popup(trigger);
                self.ui.information_dialog = InformationDialog::KeyboardMouse;
            }
        }
    }

    fn set_explicit_language(&mut self, tag: &'static str) {
        self.ui
            .locale
            .set_preference(crate::i18n::preference::UiLanguagePreference::Explicit(tag));
        self.mark_language_changed();
    }

    fn use_system_language(&mut self) {
        self.ui
            .locale
            .use_system_language(&crate::i18n::os::SystemLocaleSource);
        self.mark_language_changed();
    }

    fn update_render_preference(&mut self, update: impl FnOnce(&mut crate::settings::Settings)) {
        update(&mut self.persistence.settings);
        self.ui.render_preferences_changed = true;
        self.persistence.settings_persistence.mark_dirty();
    }

    fn update_persisted_setting(&mut self, update: impl FnOnce(&mut crate::settings::Settings)) {
        update(&mut self.persistence.settings);
        self.persistence.settings_persistence.mark_dirty();
    }

    fn mark_language_changed(&mut self) {
        self.persistence.language_persistence.mark_dirty();
        // Send the localized native title on the next frame.
        self.ui.native_title_sent = false;
    }
}

fn close_settings_popup(trigger: &egui::Response) {
    egui::Popup::close_id(&trigger.ctx, settings_popup_id());
}

#[cfg(test)]
mod tests;
