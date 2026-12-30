//! Persisted viewer preferences: schema, defaults, legacy migration, loading, and atomic save.

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

pub(crate) use occluview_ui::settings::{
    RulerLineAngle, ScrollBehavior, ThemePreference, UnitDisplay, ViewportBackground,
};

const SETTINGS_FILE: &str = "settings.json";

const SETTINGS_RETRY_DELAY: Duration = Duration::from_secs(5);

/// Number of sculpt radius slots.
const SCULPT_RADII_COUNT: usize = 3;
/// Default sculpt radii in millimeters.
const DEFAULT_SCULPT_RADII_MM: [f32; SCULPT_RADII_COUNT] = [0.75, 0.5, 0.5];
/// Default sculpt strengths.
const DEFAULT_SCULPT_STRENGTHS: [f32; 2] = [0.35, 0.15];
/// Smallest clamped sculpt sensitivity.
pub(crate) const SCULPT_SENSITIVITY_MIN: f32 = 0.25;
/// Largest clamped sculpt sensitivity multiplier; a domain value, not a layout step.
pub(crate) const SCULPT_SENSITIVITY_MAX: f32 = 4.0_f32;
/// Smallest clamped UI scale.
pub(crate) const UI_SCALE_MIN: f32 = 0.85;
/// Largest clamped UI scale.
pub(crate) const UI_SCALE_MAX: f32 = 1.5;
/// Legacy sculpt size span used for radius migration.
const LEGACY_SCULPT_SIZE_SPAN: f32 = 99.0;
/// Minimum legacy sculpt radius in millimeters.
const LEGACY_SCULPT_RADIUS_MIN_MM: f32 = 0.4;
/// Maximum legacy sculpt radius in millimeters; a domain value, not a layout step.
const LEGACY_SCULPT_RADIUS_MAX_MM: f32 = 12.0_f32;
/// Maximum secondary sculpt radius in millimeters.
const SCULPT_SECONDARY_RADIUS_MAX_MM: f32 = 2.5;
/// Legacy sculpt intensity span used for strength migration.
const LEGACY_SCULPT_INTENSITY_SPAN: f32 = 100.0;
/// Minimum clamped primary sculpt strength.
const SCULPT_STRENGTH_MIN: f32 = 0.05;
/// Minimum clamped secondary sculpt strength.
const SCULPT_SECONDARY_STRENGTH_MIN: f32 = 0.01;

pub(crate) const RECENT_FILES_LIMIT: usize = 8;

/// Startup and export boolean preferences, grouped to keep [`Settings`] compact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SettingsFlags {
    pub(crate) remember_export_dir: bool,
    pub(crate) update_check_on_start: bool,
    pub(crate) frame_scene_on_open: bool,
    #[serde(flatten)]
    interaction: SettingsInteractionFlags,
}

impl Default for SettingsFlags {
    fn default() -> Self {
        Self {
            remember_export_dir: false,
            update_check_on_start: true,
            frame_scene_on_open: true,
            interaction: SettingsInteractionFlags::default(),
        }
    }
}

/// Interaction boolean preferences, grouped to keep [`Settings`] compact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SettingsInteractionFlags {
    pub(crate) double_click_resets_camera: bool,
    pub(crate) show_cut_ghost: bool,
    pub(crate) remember_sculpt_brush: bool,
}

impl Default for SettingsInteractionFlags {
    fn default() -> Self {
        Self {
            double_click_resets_camera: true,
            show_cut_ghost: true,
            remember_sculpt_brush: true,
        }
    }
}

impl Deref for SettingsFlags {
    type Target = SettingsInteractionFlags;

    fn deref(&self) -> &Self::Target {
        &self.interaction
    }
}

impl DerefMut for SettingsFlags {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.interaction
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    #[serde(flatten)]
    flags: SettingsFlags,
    pub(crate) last_export_dir: Option<String>,
    pub(crate) orbit_sensitivity: f32,
    pub(crate) zoom_sensitivity: f32,
    pub(crate) scroll_behavior: ScrollBehavior,
    pub(crate) viewport_background: ViewportBackground,
    pub(crate) unit_display: UnitDisplay,
    pub(crate) ruler_line_angle: RulerLineAngle,
    pub(crate) ui_scale: f32,
    pub(crate) theme: ThemePreference,
    #[serde(deserialize_with = "deserialize_last_sculpt_tool")]
    pub(crate) last_sculpt_tool: crate::sculpt::tool::SculptToolKind,
    #[serde(deserialize_with = "deserialize_last_sculpt_tip")]
    pub(crate) last_sculpt_tip: crate::sculpt::tool::SculptTip,
    #[serde(default = "default_sculpt_radii_mm")]
    pub(crate) sculpt_radii_mm: [f32; SCULPT_RADII_COUNT],
    #[serde(deserialize_with = "deserialize_sculpt_radius_share")]
    pub(crate) sculpt_radius_share: Option<f32>,
    #[serde(default = "default_sculpt_strengths")]
    pub(crate) sculpt_strengths: [f32; 2],
    #[serde(default, rename = "sculpt_size", skip_serializing)]
    legacy_sculpt_size: Option<f32>,
    #[serde(default, rename = "sculpt_intensity", skip_serializing)]
    legacy_sculpt_intensity: Option<f32>,
}

impl Deref for Settings {
    type Target = SettingsFlags;

    fn deref(&self) -> &Self::Target {
        &self.flags
    }
}

impl DerefMut for Settings {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.flags
    }
}

const fn default_sculpt_radii_mm() -> [f32; SCULPT_RADII_COUNT] {
    DEFAULT_SCULPT_RADII_MM
}

const fn default_sculpt_strengths() -> [f32; 2] {
    DEFAULT_SCULPT_STRENGTHS
}

fn deserialize_last_sculpt_tool<'de, D>(
    deserializer: D,
) -> std::result::Result<crate::sculpt::tool::SculptToolKind, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("smooth") => crate::sculpt::tool::SculptToolKind::Smooth,
        _ => crate::sculpt::tool::SculptToolKind::AddRemove,
    })
}

fn deserialize_last_sculpt_tip<'de, D>(
    deserializer: D,
) -> std::result::Result<crate::sculpt::tool::SculptTip, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("knife") => crate::sculpt::tool::SculptTip::Knife,
        Some("cylinder") => crate::sculpt::tool::SculptTip::Cylinder,
        _ => crate::sculpt::tool::SculptTip::Ball,
    })
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Share is stored as f32; out-of-range conversions are filtered and then clamped at use."
)]
fn deserialize_sculpt_radius_share<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value
        .as_f64()
        .map(|share| share as f32)
        .filter(|share| share.is_finite()))
}

/// Default legacy sculpt size; a domain value, not a layout step.
const LEGACY_SCULPT_SIZE_DEFAULT: f32 = 40.0_f32;

/// Default legacy sculpt intensity; a domain value, not a layout step.
const LEGACY_SCULPT_INTENSITY_DEFAULT: f32 = 50.0;

impl Default for Settings {
    fn default() -> Self {
        Self {
            flags: SettingsFlags::default(),
            last_export_dir: None,
            orbit_sensitivity: 1.0,
            zoom_sensitivity: 1.0,
            scroll_behavior: ScrollBehavior::default(),
            viewport_background: ViewportBackground::default(),
            unit_display: UnitDisplay::default(),
            ruler_line_angle: RulerLineAngle::default(),
            ui_scale: 1.0,
            theme: ThemePreference::default(),
            last_sculpt_tool: crate::sculpt::tool::SculptToolKind::default(),
            last_sculpt_tip: crate::sculpt::tool::SculptTip::default(),
            sculpt_radii_mm: default_sculpt_radii_mm(),
            sculpt_radius_share: None,
            sculpt_strengths: default_sculpt_strengths(),
            legacy_sculpt_size: None,
            legacy_sculpt_intensity: None,
        }
    }
}

impl Settings {
    pub(crate) fn orbit_sensitivity(&self) -> f32 {
        self.orbit_sensitivity
            .clamp(SCULPT_SENSITIVITY_MIN, SCULPT_SENSITIVITY_MAX)
    }

    pub(crate) fn zoom_sensitivity(&self) -> f32 {
        self.zoom_sensitivity
            .clamp(SCULPT_SENSITIVITY_MIN, SCULPT_SENSITIVITY_MAX)
    }

    pub(crate) fn ui_scale(&self) -> f32 {
        self.ui_scale.clamp(UI_SCALE_MIN, UI_SCALE_MAX)
    }

    #[allow(
        clippy::float_cmp,
        reason = "A tolerance could overwrite a saved preference."
    )]
    fn migrate_legacy_sculpt_preferences(
        &mut self,
        has_explicit_radii: bool,
        has_explicit_strengths: bool,
    ) {
        if let Some(size) = self.legacy_sculpt_size.take()
            && !has_explicit_radii
        {
            if size == LEGACY_SCULPT_SIZE_DEFAULT {
                self.sculpt_radii_mm = default_sculpt_radii_mm();
            } else {
                let fraction = ((size - 1.0) / LEGACY_SCULPT_SIZE_SPAN).clamp(0.0, 1.0);
                let radius = LEGACY_SCULPT_RADIUS_MIN_MM
                    + fraction * (LEGACY_SCULPT_RADIUS_MAX_MM - LEGACY_SCULPT_RADIUS_MIN_MM);
                self.sculpt_radii_mm = [
                    radius.clamp(SCULPT_SENSITIVITY_MIN, SCULPT_SENSITIVITY_MAX),
                    radius.clamp(SCULPT_SENSITIVITY_MIN, SCULPT_SECONDARY_RADIUS_MAX_MM),
                    radius.clamp(SCULPT_SENSITIVITY_MIN, 2.0),
                ];
            }
        }
        if let Some(intensity) = self.legacy_sculpt_intensity.take()
            && !has_explicit_strengths
        {
            if intensity == LEGACY_SCULPT_INTENSITY_DEFAULT {
                self.sculpt_strengths = default_sculpt_strengths();
            } else {
                let strength = (intensity / LEGACY_SCULPT_INTENSITY_SPAN).clamp(0.0, 1.0);
                self.sculpt_strengths = [
                    strength.clamp(SCULPT_STRENGTH_MIN, 1.0),
                    strength.clamp(SCULPT_SECONDARY_STRENGTH_MIN, 1.0),
                ];
            }
        }
    }

    /// A number beyond `f32::MAX` reads as infinity, which JSON cannot store.
    fn reset_non_finite_values(&mut self) {
        let defaults = Self::default();
        let fields = [
            (&mut self.orbit_sensitivity, defaults.orbit_sensitivity),
            (&mut self.zoom_sensitivity, defaults.zoom_sensitivity),
            (&mut self.ui_scale, defaults.ui_scale),
        ];
        let radii = self
            .sculpt_radii_mm
            .iter_mut()
            .zip(defaults.sculpt_radii_mm);
        let strengths = self
            .sculpt_strengths
            .iter_mut()
            .zip(defaults.sculpt_strengths);
        for (value, fallback) in fields.into_iter().chain(radii).chain(strengths) {
            if !value.is_finite() {
                *value = fallback;
            }
        }
        self.legacy_sculpt_size = self.legacy_sculpt_size.filter(|value| value.is_finite());
        self.legacy_sculpt_intensity = self
            .legacy_sculpt_intensity
            .filter(|value| value.is_finite());
    }

    fn from_json_slice(bytes: &[u8]) -> std::result::Result<Self, serde_json::Error> {
        let serialized: serde_json::Value = serde_json::from_slice(bytes)?;
        let has_explicit_radii = serialized.get("sculpt_radii_mm").is_some();
        let has_explicit_strengths = serialized.get("sculpt_strengths").is_some();
        let mut settings: Self = serde_json::from_value(serialized)?;
        settings.reset_non_finite_values();
        settings.migrate_legacy_sculpt_preferences(has_explicit_radii, has_explicit_strengths);
        Ok(settings)
    }

    fn path() -> Option<PathBuf> {
        crate::desktop::paths::app_state_dir().map(|dir| dir.join(SETTINGS_FILE))
    }

    pub(crate) fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match occluview_formats::read_regular_file(&path) {
            Ok(bytes) => Self::load_from_bytes(&path, &bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                tracing::warn!(%error, "settings.json could not be read; using defaults");
                Self::default()
            }
        }
    }

    fn load_from_bytes(path: &Path, bytes: &[u8]) -> Self {
        match Self::from_json_slice(bytes) {
            Ok(settings) => settings,
            Err(error) => {
                tracing::warn!(%error, "settings.json is invalid; using defaults");
                let backup = path.with_extension("json.bak");
                if let Err(backup_error) = std::fs::rename(path, &backup) {
                    tracing::warn!(
                        %backup_error,
                        "could not preserve the invalid settings file"
                    );
                }
                Self::default()
            }
        }
    }

    pub(crate) fn save(&self) -> Result<()> {
        let path = Self::path().context("application state directory is unavailable")?;
        self.save_to(&path)
    }

    pub(crate) fn set_remember_export_dir(&mut self, remember: bool, current: Option<&Path>) {
        self.remember_export_dir = remember;
        self.last_export_dir = if remember {
            current.and_then(Path::to_str).map(str::to_owned)
        } else {
            None
        };
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        let parent = path
            .parent()
            .context("settings path has no parent directory")?;
        std::fs::create_dir_all(parent).context("could not create settings directory")?;

        let bytes = serde_json::to_vec_pretty(self).context("could not serialize settings")?;
        let temporary = path.with_extension("json.tmp");
        if let Err(error) = crate::files::write_fresh_file(&temporary, &bytes) {
            occluview_formats::remove_best_effort(&temporary);
            return Err(error).context("could not write settings file");
        }

        if let Err(error) = std::fs::rename(&temporary, path) {
            occluview_formats::remove_best_effort(&temporary);
            return Err(error).context("could not replace settings file");
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
pub(crate) struct SettingsPersistence {
    dirty: bool,
    retry_at: Option<Instant>,
    error: Option<String>,
}

impl SettingsPersistence {
    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
        self.retry_at = None;
    }

    pub(crate) fn should_attempt(&self, now: Instant) -> bool {
        self.dirty && self.retry_at.is_none_or(|deadline| now >= deadline)
    }

    pub(crate) fn record_success(&mut self) {
        self.dirty = false;
        self.retry_at = None;
        self.error = None;
    }

    pub(crate) fn record_failure(&mut self, now: Instant, error: String) {
        self.dirty = true;
        self.retry_at = Some(now + SETTINGS_RETRY_DELAY);
        self.error = Some(error);
    }

    pub(crate) fn retry_after(&self, now: Instant) -> Option<Duration> {
        self.dirty
            .then_some(self.retry_at)
            .flatten()
            .map(|deadline| deadline.saturating_duration_since(now))
    }

    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    #[cfg(test)]
    fn is_dirty(&self) -> bool {
        self.dirty
    }
}

#[cfg(test)]
mod tests;
