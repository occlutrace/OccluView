//! Resolve the per-user application state directory for persisted viewer state.

use std::path::PathBuf;

#[cfg(not(any(test, feature = "test-support")))]
const APP_STATE_DIR_NAME: &str = "OccluView";

/// Redirect the application state directory in tests.
#[cfg(any(test, feature = "test-support"))]
pub const TEST_STATE_DIR_ENV: &str = "OCCLUVIEW_TEST_STATE_DIR";

/// Root for persisted viewer state and single-instance files: settings, recent
/// files, language preference, update state, startup journal, crash reports,
/// and the single-instance lock and open-request handoff; `None` when no
/// absolute platform base is available. Test builds resolve only an explicit
/// `TEST_STATE_DIR_ENV` override and never the operator's state directory.
pub fn app_state_dir() -> Option<PathBuf> {
    #[cfg(any(test, feature = "test-support"))]
    {
        std::env::var_os(TEST_STATE_DIR_ENV).map(PathBuf::from)
    }
    #[cfg(not(any(test, feature = "test-support")))]
    {
        platform_state_base_dir().map(|base| base.join(APP_STATE_DIR_NAME))
    }
}

#[cfg(all(windows, not(any(test, feature = "test-support"))))]
fn platform_state_base_dir() -> Option<PathBuf> {
    windows_state_base_dir_from_env(
        std::env::var_os("APPDATA").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
    )
}

#[cfg(all(windows, any(test, not(feature = "test-support"))))]
fn windows_state_base_dir_from_env(
    appdata: Option<PathBuf>,
    local_appdata: Option<PathBuf>,
) -> Option<PathBuf> {
    appdata
        .filter(|path| path.is_absolute())
        .or_else(|| local_appdata.filter(|path| path.is_absolute()))
}

#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
fn platform_state_base_dir() -> Option<PathBuf> {
    macos_state_base_dir_from_home(std::env::var_os("HOME").map(PathBuf::from))
}

#[cfg(all(target_os = "macos", any(test, not(feature = "test-support"))))]
fn macos_state_base_dir_from_home(home: Option<PathBuf>) -> Option<PathBuf> {
    home.filter(|path| path.is_absolute())
        .map(|home| home.join("Library/Application Support"))
}

#[cfg(all(
    not(any(windows, target_os = "macos")),
    not(any(test, feature = "test-support"))
))]
fn platform_state_base_dir() -> Option<PathBuf> {
    unix_state_base_dir_from_env(
        std::env::var_os("XDG_STATE_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

#[cfg(all(
    not(any(windows, target_os = "macos")),
    any(test, not(feature = "test-support"))
))]
fn unix_state_base_dir_from_env(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn unix_state_dir_prefers_xdg_state_home() {
        assert_eq!(
            unix_state_base_dir_from_env(
                Some(PathBuf::from("/tmp/xdg-state")),
                Some(PathBuf::from("/home/user")),
            ),
            Some(PathBuf::from("/tmp/xdg-state"))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unix_state_dir_falls_back_to_home_local_state() {
        assert_eq!(
            unix_state_base_dir_from_env(None, Some(PathBuf::from("/home/user"))),
            Some(PathBuf::from("/home/user/.local/state"))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unix_state_dir_ignores_empty_or_relative_xdg_state_home() {
        assert_eq!(
            unix_state_base_dir_from_env(
                Some(PathBuf::from("")),
                Some(PathBuf::from("/home/user")),
            ),
            Some(PathBuf::from("/home/user/.local/state"))
        );
        assert_eq!(
            unix_state_base_dir_from_env(
                Some(PathBuf::from("relative/state")),
                Some(PathBuf::from("/home/user")),
            ),
            Some(PathBuf::from("/home/user/.local/state"))
        );
        assert_eq!(
            unix_state_base_dir_from_env(None, Some(PathBuf::from(""))),
            None
        );
        assert_eq!(
            unix_state_base_dir_from_env(None, Some(PathBuf::from("relative/home"))),
            None
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_state_dir_uses_application_support() {
        assert_eq!(
            macos_state_base_dir_from_home(Some(PathBuf::from("/Users/operator"))),
            Some(PathBuf::from("/Users/operator/Library/Application Support"))
        );
        assert_eq!(macos_state_base_dir_from_home(None), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_state_dir_ignores_empty_or_relative_home() {
        assert_eq!(
            macos_state_base_dir_from_home(Some(PathBuf::from(""))),
            None
        );
        assert_eq!(
            macos_state_base_dir_from_home(Some(PathBuf::from("relative"))),
            None
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_state_dir_prefers_roaming_appdata_to_preserve_existing_state() {
        assert_eq!(
            windows_state_base_dir_from_env(
                Some(PathBuf::from(r"C:\Users\me\AppData\Roaming")),
                Some(PathBuf::from(r"C:\Users\me\AppData\Local")),
            ),
            Some(PathBuf::from(r"C:\Users\me\AppData\Roaming"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_state_dir_falls_back_to_local_appdata() {
        assert_eq!(
            windows_state_base_dir_from_env(
                None,
                Some(PathBuf::from(r"C:\Users\me\AppData\Local"))
            ),
            Some(PathBuf::from(r"C:\Users\me\AppData\Local"))
        );
        assert_eq!(windows_state_base_dir_from_env(None, None), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_state_dir_ignores_empty_or_relative_base_directories() {
        assert_eq!(
            windows_state_base_dir_from_env(
                Some(PathBuf::from("")),
                Some(PathBuf::from(r"C:\Users\me\AppData\Local")),
            ),
            Some(PathBuf::from(r"C:\Users\me\AppData\Local"))
        );
        assert_eq!(
            windows_state_base_dir_from_env(Some(PathBuf::from("Roaming")), None),
            None
        );
    }
}
