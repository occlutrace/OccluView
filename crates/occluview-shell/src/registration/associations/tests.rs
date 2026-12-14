use super::{
    format_file_type_name, format_icon_value, format_legacy_progid, format_open_command,
    format_progid, is_occluview_default_icon_value, is_registered_icon_value,
    system_file_association_shell_ex_key, utf16_to_string, THUMBNAIL_PROVIDER_CATEGORY,
};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
use windows::core::HSTRING;

fn unique_temp_dir(name: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!("occluview-{name}-{}-{stamp}", std::process::id()))
}

#[test]
fn format_icon_value_prefers_sibling_icon_when_present() {
    let temp_dir = unique_temp_dir("icon-present");
    fs::create_dir_all(&temp_dir).expect("temp dir should be created");
    let app_path = temp_dir.join("occluview.exe");
    let icon_path = temp_dir.join("occluview-3d.ico");
    fs::write(&icon_path, b"icon").expect("icon fixture should be written");

    let value = format_icon_value(&HSTRING::from(app_path.to_string_lossy().as_ref()));
    assert_eq!(value, HSTRING::from(icon_path.to_string_lossy().as_ref()));

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn format_icon_value_falls_back_to_executable_when_sibling_icon_is_missing() {
    let exe = unique_temp_dir("icon-missing").join("occluview.exe");
    let value = format_icon_value(&HSTRING::from(exe.to_string_lossy().as_ref()));
    assert_eq!(value, HSTRING::from(format!("{},0", exe.display())));
}

#[test]
fn open_command_keeps_a_path_that_is_not_valid_utf16() {
    let path = HSTRING::from_wide(&[0x0043, 0x003A, 0x005C, 0xD800]);
    let command = format_open_command(&path);
    assert_eq!(
        &command[..],
        &[
            0x0022, 0x0043, 0x003A, 0x005C, 0xD800, 0x0022, 0x0020, 0x0022, 0x0025, 0x0031, 0x0022
        ][..]
    );
}

#[test]
fn icon_fallback_keeps_a_path_that_is_not_valid_utf16() {
    let temp_dir = unique_temp_dir("icon-unpaired-surrogate");
    let mut units: Vec<u16> = temp_dir.to_string_lossy().encode_utf16().collect();
    units.push(u16::from(b'\\'));
    units.push(0xD800);
    units.extend("\\occluview.exe".encode_utf16());
    let app_path = HSTRING::from_wide(&units);

    let mut expected = units.clone();
    expected.extend([0x002C, 0x0030]);
    assert_eq!(&format_icon_value(&app_path)[..], &expected[..]);
}

#[test]
fn system_file_association_shell_ex_key_uses_the_expected_registry_path() {
    assert_eq!(
        utf16_to_string(&system_file_association_shell_ex_key(
            "stl",
            THUMBNAIL_PROVIDER_CATEGORY
        )),
        "SystemFileAssociations\\.stl\\ShellEx\\{E357FCCD-A995-4576-B01F-234630154E96}"
    );
}

#[test]
fn default_icon_cleanup_matches_only_occluview_owned_icons() {
    let owned_values = [
        r"C:\Program Files\OccluView\occluview-3d.ico",
        r"C:/Program Files/OccluView/occluview-3d.ico",
        r"C:\Program Files\OccluView\occluview.exe",
        r"C:\Program Files\OccluView\occluview.exe,0",
    ];
    for value in owned_values {
        assert!(
            is_occluview_default_icon_value(&HSTRING::from(value)),
            "expected OccluView-owned default icon value to be selected for cleanup: {value}"
        );
    }
}

#[test]
fn default_icon_cleanup_rejects_foreign_icons_even_with_similar_names() {
    let foreign_values = [
        r"C:\Program Files\OtherApp\occluview-3d.ico",
        r"C:\Program Files\OtherApp\occluview.exe,1",
        r"C:\Program Files\OtherApp\mesh.ico",
        r"C:\Program Files\OccluView\custom.ico",
    ];
    for value in foreign_values {
        assert!(
            !is_occluview_default_icon_value(&HSTRING::from(value)),
            "foreign icon value should survive unregister cleanup: {value}"
        );
    }
}

#[test]
fn default_icon_cleanup_matches_occluview_icon_with_an_explicit_index() {
    assert!(
        is_occluview_default_icon_value(&HSTRING::from(
            r"C:\Program Files\OccluView\occluview-3d.ico,0"
        )),
        "an indexed OccluView icon value must be removed on uninstall"
    );
    assert!(!is_occluview_default_icon_value(&HSTRING::from(
        r"C:\Program Files\OtherApp\occluview-3d.ico,0"
    )));
}

#[test]
fn default_icon_cleanup_matches_the_registered_icon_in_a_renamed_folder() {
    let dll = HSTRING::from(r"D:\Apps\MeshViewer\occluview_shell.dll");
    for owned in [
        r"D:\Apps\MeshViewer\occluview-3d.ico",
        r"D:\Apps\MeshViewer\occluview-3d.ico,0",
        r"D:\Apps\MeshViewer\occluview.exe",
        r"D:\Apps\MeshViewer\occluview.exe,0",
    ] {
        assert!(
            is_registered_icon_value(&HSTRING::from(owned), &dll),
            "the install's own icon value must be removed on uninstall: {owned}"
        );
    }
    assert!(
        !is_registered_icon_value(
            &HSTRING::from(r"D:\Apps\OtherViewer\occluview-3d.ico"),
            &dll
        ),
        "another folder's icon value must survive uninstall"
    );
}

#[test]
fn progid_and_type_names_match_the_installer_contract() {
    assert_eq!(format_progid("stl"), "MeshFile.STL");
    assert_eq!(format_progid("glb"), "MeshFile.GLB");
    assert_eq!(format_legacy_progid("obj"), "OccluView.Mesh.OBJ");
    assert_eq!(format_file_type_name("off"), "OFF File");
}
