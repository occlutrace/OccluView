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
