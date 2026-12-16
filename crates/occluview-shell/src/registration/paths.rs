//! Windows shell path helpers for locating the sibling app executable and checking paths.
//! UTF-16 HSTRING values convert to owned Rust strings lossily.

use windows::Win32::Storage::FileSystem::GetFileAttributesW;
use windows::core::{HSTRING, PCWSTR};

use crate::APP_EXE_NAME;
use crate::com::sibling_path;

/// App exe beside `dll_path`; `None` if it is missing.
pub(super) fn app_exe_path(dll_path: &HSTRING) -> Option<HSTRING> {
    let exe = sibling_path(dll_path, APP_EXE_NAME)?;
    path_exists(&exe).then_some(exe)
}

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
