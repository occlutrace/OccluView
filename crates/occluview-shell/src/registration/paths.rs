use crate::APP_EXE_NAME;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Storage::FileSystem::GetFileAttributesW;

/// App exe beside `dll_path`; `None` if it is missing.
pub(super) fn app_exe_path(dll_path: &HSTRING) -> Option<HSTRING> {
    let exe = sibling_path(dll_path, APP_EXE_NAME)?;
    path_exists(&exe).then_some(exe)
}

pub(super) fn sibling_path(path: &HSTRING, filename: &str) -> Option<HSTRING> {
    let wide: &[u16] = path;
    let sep = wide.iter().rposition(|&c| c == u16::from(b'\\'))?;
    let dir = &wide[..=sep];
    let filename: Vec<u16> = filename.encode_utf16().collect();
    let mut full = dir.to_vec();
    full.extend_from_slice(&filename);
    Some(HSTRING::from_wide(&full))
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
