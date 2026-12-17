//! Persistence-owned state: settings, recent files, export directory, language
//! sidecar, and update notice.
//!
//! Only the UI thread mutates this state; document content lives in
//! [`DocumentState`](super::state_document::DocumentState).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::desktop::paths::app_state_dir;
use crate::desktop::recent_files::RecentFiles;
use crate::desktop::update_notice::UpdateNotice;
use crate::files::{load_recent_files, save_recent_files};
use crate::i18n::preference::{UiLanguagePreference, save as save_language_preference};
use crate::mesh_editor::overlay;
use crate::sculpt::tool::{SculptTip, SculptToolKind};
use crate::settings::{RECENT_FILES_LIMIT, Settings, SettingsPersistence};

use super::workspace::id::SceneKey;

/// How long sculpt control changes wait before settings are marked dirty.
const SCULPT_SETTINGS_PERSIST_DELAY: Duration = Duration::from_secs(1);

/// Persisted settings, recent files, export directory, and update-notice state.
pub(super) struct PersistenceState {
    pub(super) settings: Settings,
    pub(super) settings_persistence: SettingsPersistence,
    /// Retry state for the language sidecar, which has its own file.
    pub(super) language_persistence: SettingsPersistence,
    pub(super) recent_files: RecentFiles,
    /// False while the on-disk history is unknown or unreadable.
    pub(super) recent_files_writable: bool,
    pub(super) last_export_dir: Option<PathBuf>,
    pub(super) update_notice: UpdateNotice,
    sculpt_settings_last_change_at: Option<Instant>,
    sculpt_preferences_scene: Option<SceneKey>,
}

impl PersistenceState {
    pub(super) fn new() -> Self {
        let settings = Settings::load();
        let loaded_recent_files = load_recent_files(RECENT_FILES_LIMIT);
        let last_export_dir = if settings.remember_export_dir {
            settings.last_export_dir.as_ref().map(PathBuf::from)
        } else {
            None
        };
        let update_check_on_start = settings.update_check_on_start;
        Self {
            recent_files: loaded_recent_files.recent_files,
            recent_files_writable: loaded_recent_files.may_write_recent,
            settings,
            settings_persistence: SettingsPersistence::default(),
            language_persistence: SettingsPersistence::default(),
            last_export_dir,
            update_notice: UpdateNotice::begin_check(update_check_on_start),
            sculpt_settings_last_change_at: None,
            sculpt_preferences_scene: None,
        }
    }

    #[cfg(test)]
    pub(super) fn for_tests() -> Self {
        Self {
            settings: Settings::default(),
            settings_persistence: SettingsPersistence::default(),
            language_persistence: SettingsPersistence::default(),
            recent_files: RecentFiles::new(1),
            recent_files_writable: true,
            last_export_dir: None,
            update_notice: UpdateNotice::begin_check(false),
            sculpt_settings_last_change_at: None,
            sculpt_preferences_scene: None,
        }
    }

    pub(super) fn push_recent_paths(&mut self, paths: &[PathBuf]) {
        if self.recent_files_writable {
            self.recent_files.push_paths(paths);
        }
    }

    pub(super) fn save_recent_files(&self) {
        save_recent_files(&self.recent_files, self.recent_files_writable);
    }

    pub(super) fn clear_recent_files(&mut self) {
        mark_recent_files_cleared(&mut self.recent_files, &mut self.recent_files_writable);
        self.save_recent_files();
    }

    pub(super) fn persist_settings_if_due(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if self.settings_persistence.should_attempt(now) {
            match self.settings.save() {
                Ok(()) => self.settings_persistence.record_success(),
                Err(error) => {
                    tracing::warn!(%error, "could not persist viewer preferences");
                    self.settings_persistence
                        .record_failure(now, error.to_string());
                }
            }
        }
        if let Some(delay) = self.settings_persistence.retry_after(now) {
            ctx.request_repaint_after(delay);
        }
    }

    /// Persist the language sidecar on the settings rhythm, with its own retry state.
    pub(super) fn persist_language_if_due(
        &mut self,
        ctx: &egui::Context,
        preference: &UiLanguagePreference,
    ) {
        let now = Instant::now();
        if self.language_persistence.should_attempt(now) {
            match app_state_dir() {
                Some(dir) => match save_language_preference(&dir, preference) {
                    Ok(()) => self.language_persistence.record_success(),
                    Err(error) => {
                        tracing::warn!(%error, "could not persist language preference");
                        self.language_persistence
                            .record_failure(now, error.to_string());
                    }
                },
                None => self
                    .language_persistence
                    .record_failure(now, "application state directory is unavailable".to_owned()),
            }
        }
        if let Some(delay) = self.language_persistence.retry_after(now) {
            ctx.request_repaint_after(delay);
        }
    }

    /// On the first frame of a new active scene with remembering on, seed its brush
    /// from the shared settings, then sync the active scene's controls back.
    pub(super) fn sync_active_sculpt_preferences(
        &mut self,
        ctx: &egui::Context,
        scene_key: SceneKey,
    ) {
        if self.sculpt_preferences_scene != Some(scene_key) {
            if self.settings.remember_sculpt_brush {
                let mut settings = self.settings.clone();
                super::state::restore_sculpt_preferences(ctx, scene_key, &mut settings);
            }
            self.sculpt_preferences_scene = Some(scene_key);
        }
        self.sync_sculpt_preferences(ctx, scene_key);
    }

    /// Mirror sculpt settings into preferences while "remember brush settings" is on.
    pub(super) fn sync_sculpt_preferences(&mut self, ctx: &egui::Context, scene_key: SceneKey) {
        if !self.settings.remember_sculpt_brush {
            self.sculpt_settings_last_change_at = None;
            return;
        }
        let radii = SculptTip::ALL.map(|tip| overlay::sculpt_radius_mm(ctx, scene_key, tip));
        let strengths = [SculptToolKind::AddRemove, SculptToolKind::Smooth]
            .map(|kind| overlay::sculpt_strength(ctx, scene_key, kind));
        let tip = overlay::sculpt_tip(ctx, scene_key);
        let radius_share = overlay::sculpt_radius_share(ctx, scene_key);
        let tip_changed = self.settings.last_sculpt_tip != tip;
        let share_changed = self
            .settings
            .sculpt_radius_share
            .is_none_or(|stored| stored.to_bits() != radius_share.to_bits());
        let changed = self
            .settings
            .sculpt_radii_mm
            .iter()
            .zip(radii)
            .any(|(before, after)| (before - after).abs() > f32::EPSILON)
            || self
                .settings
                .sculpt_strengths
                .iter()
                .zip(strengths)
                .any(|(before, after)| (before - after).abs() > f32::EPSILON)
            || tip_changed
            || share_changed;
        if changed {
            self.settings.sculpt_radii_mm = radii;
            self.settings.sculpt_radius_share = Some(radius_share);
            self.settings.sculpt_strengths = strengths;
            self.settings.last_sculpt_tip = tip;
            self.sculpt_settings_last_change_at = Some(Instant::now());
            ctx.request_repaint_after(SCULPT_SETTINGS_PERSIST_DELAY);
        }
        // Sample the latest values before flushing; a closing window runs no timer.
        if self.sculpt_settings_last_change_at.is_some()
            && ctx.input(|i| i.viewport().close_requested())
        {
            self.sculpt_settings_last_change_at = None;
            self.settings_persistence.mark_dirty();
        } else if let Some(since) = self.sculpt_settings_last_change_at {
            let settled = SCULPT_SETTINGS_PERSIST_DELAY.saturating_sub(since.elapsed());
            if settled.is_zero() {
                self.sculpt_settings_last_change_at = None;
                self.settings_persistence.mark_dirty();
            } else {
                ctx.request_repaint_after(settled);
            }
        }
    }
}

fn mark_recent_files_cleared(recent_files: &mut RecentFiles, writable: &mut bool) {
    recent_files.clear();
    *writable = true;
}

#[cfg(test)]
mod tests;
