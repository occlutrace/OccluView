//! Platform state-base resolution helpers shared by production and test builds.

use std::path::PathBuf;

/// Windows roaming/local application-data fallback; relative paths are ignored.
#[cfg(windows)]
pub(super) fn windows_state_base_dir_from_env(
    appdata: Option<PathBuf>,
    local_appdata: Option<PathBuf>,
) -> Option<PathBuf> {
    appdata
        .filter(|path| path.is_absolute())
        .or_else(|| local_appdata.filter(|path| path.is_absolute()))
}

/// macOS application-support directory under an absolute home path.
#[cfg(target_os = "macos")]
pub(super) fn macos_state_base_dir_from_home(home: Option<PathBuf>) -> Option<PathBuf> {
    home.filter(|path| path.is_absolute())
        .map(|home| home.join("Library/Application Support"))
}

/// Linux/Unix XDG state home with a `$HOME/.local/state` fallback.
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn unix_state_base_dir_from_env(
    xdg_state_home: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    xdg_state_home
        .filter(|path| path.is_absolute())
        .or_else(|| {
            home.filter(|path| path.is_absolute())
                .map(|home| home.join(".local/state"))
        })
}
