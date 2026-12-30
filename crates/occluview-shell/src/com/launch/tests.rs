use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use super::quoted_path_parameter;

#[test]
fn preview_open_quotes_an_unpaired_surrogate_path_without_replacing_units() {
    let name = OsString::from_wide(&[0xD800, 0x2E, 0x6F, 0x62, 0x6A]);
    let params = quoted_path_parameter(&PathBuf::from(name));
    let wide: &[u16] = &params;
    assert_eq!(wide, &[0x22, 0xD800, 0x2E, 0x6F, 0x62, 0x6A, 0x22][..]);
}

#[test]
fn audit_shell_100_1_quoted_path_parameter_escapes_trailing_backslash() {
    // CommandLineToArgvW and the MSVC runtime treat the backslash before a
    // closing quote as an escape, so a trailing path backslash must be doubled.
    let params = quoted_path_parameter(&PathBuf::from(r"C:\Meshes\"));
    let wide: &[u16] = &params;
    let expected: Vec<u16> = r#""C:\Meshes\\""#.encode_utf16().collect();
    assert_eq!(wide, expected.as_slice());
}
