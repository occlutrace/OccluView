use std::path::PathBuf;

use super::normalize_output_path;

#[test]
fn repeated_terminal_output_extension_is_collapsed_before_writing() {
    assert_eq!(
        normalize_output_path(PathBuf::from("case/scan.stl.stl")),
        PathBuf::from("case/scan.stl")
    );
    assert_eq!(
        normalize_output_path(PathBuf::from("case/scan.STL.StL")),
        PathBuf::from("case/scan.StL")
    );
    assert_eq!(
        normalize_output_path(PathBuf::from("case/scan.stl.obj")),
        PathBuf::from("case/scan.stl.obj")
    );
}

#[cfg(unix)]
#[test]
fn repeated_terminal_extension_is_collapsed_for_non_utf8_names() {
    use std::ffi::OsString;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    let path = PathBuf::from(OsString::from_vec(b"scan\xff.stl.stl".to_vec()));
    let normalized = normalize_output_path(path);

    assert_eq!(normalized.as_os_str().as_bytes(), b"scan\xff.stl");
}
