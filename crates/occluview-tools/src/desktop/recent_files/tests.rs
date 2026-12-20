//! Tests for recent files storage, migration and path formatting.

use std::path::{Path, PathBuf};

use super::{NATIVE_V2_HEADER, RecentFiles, RecentFilesDecode, path_display_name};

fn entry_paths(recent: &RecentFiles) -> Vec<Vec<PathBuf>> {
    recent
        .entries()
        .iter()
        .map(|entry| entry.paths().to_vec())
        .collect()
}

fn deserialize_supported(limit: usize, stored: &str) -> RecentFiles {
    match RecentFiles::deserialize_storage(limit, stored) {
        RecentFilesDecode::Supported(recent) => recent,
        RecentFilesDecode::Unsupported => panic!("test input must use a supported format"),
    }
}

#[test]
fn push_promotes_existing_path_and_caps_length() {
    let mut recent = RecentFiles::new(3);

    recent.push("a.stl");
    recent.push("b.stl");
    recent.push("c.stl");
    recent.push("a.stl");
    recent.push("d.stl");

    let paths = entry_paths(&recent);
    assert_eq!(
        paths,
        vec![
            vec![PathBuf::from("d.stl")],
            vec![PathBuf::from("a.stl")],
            vec![PathBuf::from("c.stl")]
        ]
    );
}

#[test]
fn push_paths_keeps_scene_grouped_and_promotes_existing_entry() {
    let mut recent = RecentFiles::new(3);

    recent.push_paths(&[PathBuf::from("upper.stl"), PathBuf::from("lower.stl")]);
    recent.push("single.obj");
    recent.push_paths(&[PathBuf::from("upper.stl"), PathBuf::from("lower.stl")]);
    recent.push_paths(&[PathBuf::from("scan-a.ply"), PathBuf::from("scan-b.ply")]);

    let entries = entry_paths(&recent);
    assert_eq!(
        entries,
        vec![
            vec![PathBuf::from("scan-a.ply"), PathBuf::from("scan-b.ply")],
            vec![PathBuf::from("upper.stl"), PathBuf::from("lower.stl")],
            vec![PathBuf::from("single.obj")]
        ]
    );
}

#[test]
fn new_clamps_zero_limit_to_one() {
    let mut recent = RecentFiles::new(0);

    recent.push("a.stl");
    recent.push("b.stl");

    assert_eq!(entry_paths(&recent), vec![vec![PathBuf::from("b.stl")]]);
}

#[test]
fn serialized_round_trip_preserves_order_and_escaped_paths() {
    let mut recent = RecentFiles::new(8);
    recent.push(r"C:\cases\lower%scan.stl");
    recent.push("with\nnewline.obj");

    let serialized = recent
        .serialize()
        .expect("legacy serialization is infallible");
    assert_eq!(
        serialized,
        "with%0Anewline.obj\nC:\\cases\\lower%25scan.stl"
    );

    let restored = deserialize_supported(8, &serialized);
    assert_eq!(entry_paths(&restored), entry_paths(&recent));
}

#[test]
fn serialized_round_trip_preserves_grouped_scene_entries() {
    let mut recent = RecentFiles::new(8);
    recent.push_paths(&[
        PathBuf::from(r"C:\cases\upper scan.stl"),
        PathBuf::from(r"C:\cases\lower\tab%scan.ply"),
    ]);
    recent.push("single.obj");

    let serialized = recent
        .serialize()
        .expect("legacy serialization is infallible");
    assert!(serialized.contains('\t'));

    let restored = deserialize_supported(8, &serialized);
    let entries = entry_paths(&restored);
    assert_eq!(
        entries,
        vec![
            vec![PathBuf::from("single.obj")],
            vec![
                PathBuf::from(r"C:\cases\upper scan.stl"),
                PathBuf::from(r"C:\cases\lower\tab%scan.ply")
            ],
        ]
    );
}

#[test]
fn deserialize_deduplicates_and_ignores_empty_lines() {
    let restored = deserialize_supported(3, "a.stl\n\nb.stl\na.stl\nc.stl\nd.stl\n");

    let paths = entry_paths(&restored);
    assert_eq!(
        paths,
        vec![
            vec![PathBuf::from("a.stl")],
            vec![PathBuf::from("b.stl")],
            vec![PathBuf::from("c.stl")]
        ]
    );
}

#[test]
fn deserialize_accepts_single_path_lines_as_single_entry_scenes() {
    let restored = deserialize_supported(3, "a.stl\nb.stl\nc.stl\n");
    let entries = entry_paths(&restored);

    assert_eq!(
        entries,
        vec![
            vec![PathBuf::from("a.stl")],
            vec![PathBuf::from("b.stl")],
            vec![PathBuf::from("c.stl")]
        ]
    );
}

#[test]
fn legacy_decode_preserves_malformed_percent_sequences() {
    let restored = deserialize_supported(4, "a%b.stl\nc%2.stl\nd%zz.stl\ne%");

    assert_eq!(
        entry_paths(&restored),
        vec![
            vec![PathBuf::from("a%b.stl")],
            vec![PathBuf::from("c%2.stl")],
            vec![PathBuf::from("d%zz.stl")],
            vec![PathBuf::from("e%")]
        ]
    );
}

#[test]
fn clear_removes_all_entries() {
    let mut recent = RecentFiles::new(3);
    recent.push("a.stl");
    recent.push("b.stl");

    recent.clear();

    assert!(recent.is_empty());
    assert_eq!(
        recent
            .serialize()
            .expect("legacy serialization is infallible"),
        ""
    );
}

#[test]
fn ordinary_filename_resembling_the_v2_header_stays_legacy_v1() {
    let mut recent = RecentFiles::new(2);
    recent.push("occluview-recent-v2");

    let serialized = recent
        .serialize()
        .expect("legacy serialization is infallible");
    assert_eq!(serialized, "occluview-recent-v2");
    let restored = RecentFiles::deserialize_storage(2, &serialized);
    let RecentFilesDecode::Supported(restored) = restored else {
        panic!("legacy filename was mistaken for a native envelope");
    };
    assert_eq!(
        entry_paths(&restored),
        vec![vec![PathBuf::from("occluview-recent-v2")]]
    );
}

#[test]
fn unknown_native_version_is_not_decoded_as_an_empty_writable_list() {
    let decoded = RecentFiles::deserialize_storage(8, "\0occluview-recent-v3:abcd");
    assert!(matches!(decoded, RecentFilesDecode::Unsupported));
}

#[test]
fn future_v2_version_and_malformed_envelopes_remain_unsupported() {
    let platform = if cfg!(unix) {
        "unix_bytes"
    } else if cfg!(windows) {
        "windows_utf16"
    } else {
        "other_encoded"
    };
    let future_version = format!(
        "{NATIVE_V2_HEADER}{{\"platform\":\"{platform}\",\"version\":3,\"entries\":[[[97]]]}}"
    );
    assert!(matches!(
        RecentFiles::deserialize_storage(8, &future_version),
        RecentFilesDecode::Unsupported
    ));

    for entries in ["[]", "[[]]", "[[[]]]"] {
        let malformed = format!(
            "{NATIVE_V2_HEADER}{{\"platform\":\"{platform}\",\"version\":2,\"entries\":{entries}}}"
        );
        assert!(matches!(
            RecentFiles::deserialize_storage(8, &malformed),
            RecentFilesDecode::Unsupported
        ));
    }

    let unknown_field = format!(
        "{NATIVE_V2_HEADER}{{\"platform\":\"{platform}\",\"version\":2,\"entries\":[[[97]]],\"future\":true}}"
    );
    assert!(matches!(
        RecentFiles::deserialize_storage(8, &unknown_field),
        RecentFilesDecode::Unsupported
    ));

    let nul_path_unit = format!(
        "{NATIVE_V2_HEADER}{{\"platform\":\"{platform}\",\"version\":2,\"entries\":[[[97],[0]]]}}"
    );
    assert!(matches!(
        RecentFiles::deserialize_storage(8, &nul_path_unit),
        RecentFilesDecode::Unsupported
    ));

    let trailing_content = format!(
        "{NATIVE_V2_HEADER}{{\"platform\":\"{platform}\",\"version\":2,\"entries\":[[[97]]]}}trailing"
    );
    assert!(matches!(
        RecentFiles::deserialize_storage(8, &trailing_content),
        RecentFilesDecode::Unsupported
    ));
}

#[test]
fn foreign_platform_envelope_stays_unsupported() {
    let foreign_platform = if cfg!(unix) {
        "windows_utf16"
    } else {
        "unix_bytes"
    };
    let stored = format!(
        "{NATIVE_V2_HEADER}{{\"platform\":\"{foreign_platform}\",\"version\":2,\"entries\":[[[97]]]}}"
    );

    assert!(matches!(
        RecentFiles::deserialize_storage(8, &stored),
        RecentFilesDecode::Unsupported
    ));
}

#[cfg(unix)]
#[test]
fn native_unix_bytes_round_trip_without_splitting_a_scene_group() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let native_path = PathBuf::from(OsString::from_vec(vec![
        b'u', b'p', b'p', b'e', b'r', b'-', 0xff, b'.', b's', b't', b'l',
    ]));
    let unicode_path = PathBuf::from("lower.stl");
    let mut recent = RecentFiles::new(3);
    recent.push_paths(&[native_path.clone(), unicode_path.clone()]);
    recent.push("single.obj");

    let serialized = recent
        .serialize()
        .expect("native serialization should succeed");
    assert!(serialized.starts_with("\0occluview-recent-v2:"));
    assert!(serialized.contains("\"platform\":\"unix_bytes\""));
    assert!(serialized.contains("\"version\":2"));
    assert!(!serialized.contains('\n'));
    let RecentFilesDecode::Supported(restored) = RecentFiles::deserialize_storage(3, &serialized)
    else {
        panic!("native Unix path was not accepted by the v2 decoder");
    };
    assert_eq!(
        entry_paths(&restored),
        vec![
            vec![PathBuf::from("single.obj")],
            vec![native_path, unicode_path]
        ]
    );
}

#[cfg(windows)]
#[test]
fn native_windows_utf16_round_trip_without_splitting_a_scene_group() {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    let native_path = PathBuf::from(OsString::from_wide(&[
        u16::from(b'u'),
        u16::from(b'p'),
        0xd800,
        u16::from(b'.'),
        u16::from(b's'),
        u16::from(b't'),
        u16::from(b'l'),
    ]));
    let unicode_path = PathBuf::from(r"C:\cases\lower.stl");
    let mut recent = RecentFiles::new(3);
    recent.push_paths(&[native_path.clone(), unicode_path.clone()]);
    recent.push("single.obj");

    let serialized = recent
        .serialize()
        .expect("native serialization should succeed");
    assert!(serialized.starts_with("\0occluview-recent-v2:"));
    assert!(serialized.contains("\"platform\":\"windows_utf16\""));
    assert!(serialized.contains("\"version\":2"));
    assert!(!serialized.contains('\n'));
    let RecentFilesDecode::Supported(restored) = RecentFiles::deserialize_storage(3, &serialized)
    else {
        panic!("native Windows path was not accepted by the v2 decoder");
    };
    assert_eq!(
        entry_paths(&restored),
        vec![
            vec![PathBuf::from("single.obj")],
            vec![native_path, unicode_path]
        ]
    );
}

#[cfg(any(unix, windows))]
#[test]
fn native_serialization_keeps_scene_pairs_whole_at_the_entry_limit() {
    #[cfg(unix)]
    let native_path = {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        PathBuf::from(OsString::from_vec(b"scene-\xff.stl".to_vec()))
    };
    #[cfg(windows)]
    let native_path = {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        PathBuf::from(OsString::from_wide(&[
            u16::from(b's'),
            u16::from(b'c'),
            0xd800,
            u16::from(b'.'),
            u16::from(b's'),
            u16::from(b't'),
            u16::from(b'l'),
        ]))
    };
    let scene = vec![native_path, PathBuf::from("lower.stl")];
    let mut recent = RecentFiles::new(1);
    recent.push_paths(&scene);
    recent.push_paths(&scene);

    let serialized = recent
        .serialize()
        .expect("native serialization should succeed");
    let restored = deserialize_supported(1, &serialized);

    assert_eq!(entry_paths(&restored), vec![scene]);
}

#[test]
fn native_v2_decode_drops_duplicate_groups_and_keeps_the_limit() {
    let platform = if cfg!(unix) {
        "unix_bytes"
    } else if cfg!(windows) {
        "windows_utf16"
    } else {
        "other_encoded"
    };
    let stored = format!(
        "{NATIVE_V2_HEADER}{{\"platform\":\"{platform}\",\"version\":2,\"entries\":[[[97]],[[97]],[[98]],[[99]]]}}"
    );

    let restored = deserialize_supported(2, &stored);

    assert_eq!(
        entry_paths(&restored),
        vec![vec![PathBuf::from("a")], vec![PathBuf::from("b")]]
    );
}

#[test]
fn serialized_round_trip_preserves_carriage_return_in_path() {
    let mut recent = RecentFiles::new(2);
    recent.push("with\rcarriage.stl");

    let serialized = recent
        .serialize()
        .expect("legacy serialization is infallible");
    assert_eq!(serialized, "with%0Dcarriage.stl");

    let restored = deserialize_supported(2, &serialized);
    assert_eq!(entry_paths(&restored), entry_paths(&recent));
}

#[test]
fn push_paths_ignores_empty_paths_and_an_all_empty_group() {
    let mut recent = RecentFiles::new(3);
    recent.push_paths(&[PathBuf::new()]);
    assert!(recent.is_empty());

    recent.push_paths(&[PathBuf::new(), PathBuf::from("scan.stl")]);

    assert_eq!(entry_paths(&recent), vec![vec![PathBuf::from("scan.stl")]]);
}

#[test]
fn legacy_decode_accepts_lowercase_escape_codes() {
    let restored = deserialize_supported(2, "upper%0dcase%0a.stl");

    assert_eq!(
        entry_paths(&restored),
        vec![vec![PathBuf::from("upper\rcase\n.stl")]]
    );
}

#[test]
fn serialized_round_trip_preserves_tab_in_path() {
    let mut recent = RecentFiles::new(2);
    recent.push("with\ttab.stl");

    let serialized = recent
        .serialize()
        .expect("legacy serialization is infallible");
    assert_eq!(serialized, "with%09tab.stl");

    let restored = deserialize_supported(2, &serialized);
    assert_eq!(entry_paths(&restored), entry_paths(&recent));
}

#[test]
fn path_display_name_returns_last_component_or_none() {
    assert_eq!(
        path_display_name(Path::new(r"C:\cases\upper scan.stl")),
        Some("upper scan.stl".to_owned())
    );
    assert_eq!(
        path_display_name(Path::new("/home/clinic/upper.ply")),
        Some("upper.ply".to_owned())
    );
    assert_eq!(
        path_display_name(Path::new("folder\\")),
        Some("folder".to_owned())
    );
    assert_eq!(path_display_name(Path::new("/")), None);
    assert_eq!(path_display_name(Path::new("")), None);
}
