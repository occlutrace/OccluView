use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Storage::FileSystem::GetFileAttributesW;

use crate::APP_EXE_NAME;

/// App exe beside `dll_path`; `None` if it is missing.
pub(super) fn app_exe_path(dll_path: &HSTRING) -> Option<HSTRING> {
    let exe = sibling_path(dll_path, APP_EXE_NAME)?;
    path_exists(&exe).then_some(exe)
}

/// Path of `filename` in the directory of `path`; `None` when `path` has no
/// backslash separator.
pub(super) use crate::com::sibling_path;

pub(super) fn path_exists(path: &HSTRING) -> bool {
    // SAFETY: `path` is a NUL-terminated wide string.
    let attrs = unsafe { GetFileAttributesW(PCWSTR(path.as_ptr())) };
    attrs != u32::MAX
}

pub(super) fn utf16_to_string(s: &HSTRING) -> String {
    s.to_string_lossy()
}

#[cfg(test)]
mod tests;
