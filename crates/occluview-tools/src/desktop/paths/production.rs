//! Resolve the per-user application state directory for persisted viewer state.

use std::path::PathBuf;

#[path = "platform.rs"]
mod platform;

const APP_STATE_DIR_NAME: &str = "OccluView";

/// Root for persisted viewer state and single-instance files: settings, recent
/// files, language preference, update state, startup journal, crash reports,
/// and the single-instance lock and open-request handoff; `None` when no
/// absolute platform base is available.
pub fn app_state_dir() -> Option<PathBuf> {
    platform_state_base_dir().map(|base| base.join(APP_STATE_DIR_NAME))
}

#[cfg(windows)]
fn platform_state_base_dir() -> Option<PathBuf> {
    platform::windows_state_base_dir_from_env(
        std::env::var_os("APPDATA").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
    )
}

#[cfg(target_os = "macos")]
fn platform_state_base_dir() -> Option<PathBuf> {
    platform::macos_state_base_dir_from_home(std::env::var_os("HOME").map(PathBuf::from))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn platform_state_base_dir() -> Option<PathBuf> {
    platform::unix_state_base_dir_from_env(
        std::env::var_os("XDG_STATE_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}
