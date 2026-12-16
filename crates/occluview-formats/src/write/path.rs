//! Output path normalization shared by mesh and image writers.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Collapse adjacent copies of the final extension: `scan.stl.stl` becomes `scan.stl`.
///
/// Extension matching is ASCII case-insensitive. Paths without an extension are unchanged.
pub fn normalize_output_path(path: PathBuf) -> PathBuf {
    let Some(extension) = path.extension().map(OsStr::to_os_string) else {
        return path;
    };
    if extension.is_empty() {
        return path;
    }
    let Some(mut base) = path.file_stem().map(OsStr::to_os_string) else {
        return path;
    };

    let mut repeated = false;
    while let Some(nested_extension) = Path::new(base.as_os_str()).extension() {
        if !os_str_ascii_case_equal(nested_extension, extension.as_os_str()) {
            break;
        }
        let Some(nested_stem) = Path::new(base.as_os_str()).file_stem() else {
            break;
        };
        base = nested_stem.to_os_string();
        repeated = true;
    }
    if !repeated {
        return path;
    }

    let mut file_name = base;
    file_name.push(".");
    file_name.push(extension);
    path.with_file_name(file_name)
}

/// ASCII case-insensitive comparison; non-Unix targets compare lossy UTF-8.
fn os_str_ascii_case_equal(left: &OsStr, right: &OsStr) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;

        left.as_bytes().eq_ignore_ascii_case(right.as_bytes())
    }
    #[cfg(not(unix))]
    {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    }
}

#[cfg(test)]
mod tests {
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
}
