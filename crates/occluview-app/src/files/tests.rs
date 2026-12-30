use super::*;

#[test]
fn unknown_future_format_stays_read_only_until_explicit_clear() {
    let loaded = decode_recent_files(4, "\0occluview-recent-v3:abcd");

    assert!(loaded.recent_files.is_empty());
    assert!(!loaded.may_write_recent);
}

#[test]
fn unsupported_v2_version_stays_read_only_until_explicit_clear() {
    let platform = if cfg!(unix) {
        "unix_bytes"
    } else if cfg!(windows) {
        "windows_utf16"
    } else {
        "other_encoded"
    };
    let stored = format!(
        "\0occluview-recent-v2:{{\"platform\":\"{platform}\",\"version\":3,\"entries\":[[[97]]]}}"
    );

    let loaded = decode_recent_files(4, &stored);

    assert!(loaded.recent_files.is_empty());
    assert!(!loaded.may_write_recent);
}

#[test]
fn recent_scene_label_uses_primary_file_and_extra_count() {
    let mut recent = RecentFiles::new(4);
    recent.push_paths(&[
        PathBuf::from(r"C:\cases\upper.stl"),
        PathBuf::from(r"C:\cases\lower.ply"),
    ]);

    let Some(entry) = recent.entries().first() else {
        panic!("required test setup or expected result was missing");
    };

    assert_eq!(recent_scene_label(entry), "upper.stl +1");
    assert_eq!(
        recent_scene_hover(entry),
        "C:\\cases\\upper.stl\nC:\\cases\\lower.ply"
    );
}

#[cfg(unix)]
#[test]
fn recent_save_does_not_write_through_symlink() {
    use std::os::unix::fs::symlink;

    use crate::desktop::paths::StateDirGuard;

    let root =
        std::env::temp_dir().join(format!("occluview-recent-symlink-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));
    let state_dir = root.join("state");
    std::fs::create_dir_all(&state_dir).expect("test state directory");
    let victim = root.join("victim.txt");
    std::fs::write(&victim, "keep me").expect("victim file");
    symlink(&victim, state_dir.join(RECENT_FILES_FILE)).expect("recent-files symlink");

    let guard = StateDirGuard::set(&state_dir);
    assert_eq!(
        crate::desktop::paths::app_state_dir(),
        Some(state_dir.clone()),
        "the test state directory must be active"
    );
    let mut recent_files = RecentFiles::new(4);
    recent_files.push_paths(&[PathBuf::from("/cases/upper.stl")]);
    save_recent_files(&recent_files, true);
    drop(guard);

    let victim_contents = std::fs::read_to_string(&victim).expect("victim readable");
    drop(std::fs::remove_dir_all(&root));
    assert_eq!(
        victim_contents, "keep me",
        "saving recent files must replace the state path, not overwrite a symlink target"
    );
}
