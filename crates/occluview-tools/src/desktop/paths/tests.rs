use std::ffi::OsString;
use std::path::PathBuf;

#[cfg(target_os = "macos")]
use super::platform::macos_state_base_dir_from_home;
#[cfg(not(any(windows, target_os = "macos")))]
use super::platform::unix_state_base_dir_from_env;
#[cfg(windows)]
use super::platform::windows_state_base_dir_from_env;
use super::resolve_test_state_dir;

#[test]
fn test_state_dir_uses_only_explicit_overrides() {
    assert_eq!(resolve_test_state_dir(false, None, None), None);
    assert_eq!(
        resolve_test_state_dir(
            true,
            Some(PathBuf::from("/tmp/override")),
            Some(OsString::from("/tmp/env")),
        ),
        None
    );
    assert_eq!(
        resolve_test_state_dir(
            false,
            Some(PathBuf::from("/tmp/override")),
            Some(OsString::from("/tmp/env")),
        ),
        Some(PathBuf::from("/tmp/override"))
    );
    assert_eq!(
        resolve_test_state_dir(false, None, Some(OsString::from("/tmp/env"))),
        Some(PathBuf::from("/tmp/env"))
    );
}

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
        unix_state_base_dir_from_env(Some(PathBuf::from("")), Some(PathBuf::from("/home/user")),),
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
        windows_state_base_dir_from_env(None, Some(PathBuf::from(r"C:\Users\me\AppData\Local"))),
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
