use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use super::hstring_from_path;

#[test]
fn executable_path_hstring_preserves_native_utf16_units() {
    let native_path = [
        0xD800,
        u16::from(b'.'),
        u16::from(b'e'),
        u16::from(b'x'),
        u16::from(b'e'),
    ];
    let path = PathBuf::from(OsString::from_wide(&native_path));

    let shell_path = hstring_from_path(&path);

    assert_eq!(&*shell_path, native_path.as_slice());
}
