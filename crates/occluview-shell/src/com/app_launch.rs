use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::module::own_unpinned_dll_module;

/// Path of `occluview.exe` in this DLL's directory, or `None` when the module
/// path cannot be read or does not fit the fixed buffer.
fn resolve_app_exe() -> Option<HSTRING> {
    let module = own_unpinned_dll_module().ok()?;

    let mut buffer = [0u16; 1024];
    // SAFETY: `module` is our DLL handle; `buffer` is a valid write region.
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    if len == 0 || len >= buffer.len() {
        return None;
    }
    let dll_path = HSTRING::from_wide(&buffer[..len]);
    sibling_file(&dll_path, crate::APP_EXE_NAME)
}

/// Build `filename` in the directory that contains `path`.
fn sibling_file(path: &HSTRING, filename: &str) -> Option<HSTRING> {
    let wide: &[u16] = path;
    let sep = wide.iter().rposition(|&c| c == u16::from(b'\\'))?;
    let mut full: Vec<u16> = wide[..=sep].to_vec();
    full.extend(filename.encode_utf16());
    Some(HSTRING::from_wide(&full))
}

/// Quoted `ShellExecuteW` parameter that keeps every UTF-16 unit of `path`.
fn quoted_path_parameter(path: &Path) -> HSTRING {
    let mut wide = Vec::with_capacity(path.as_os_str().len() + 2);
    wide.push(u16::from(b'"'));
    wide.extend(path.as_os_str().encode_wide());
    wide.push(u16::from(b'"'));
    HSTRING::from_wide(&wide)
}

pub(super) fn launch_in_app(hwnd: HWND, path: &Path) {
    let Some(exe) = resolve_app_exe() else {
        tracing::warn!("could not resolve occluview.exe next to the shell DLL");
        return;
    };
    // The app has no `--edit` verb, so pass only the file path.
    let params = quoted_path_parameter(path);
    // SAFETY: all string pointers stay alive across this synchronous call.
    let result = unsafe {
        ShellExecuteW(
            Some(hwnd),
            w!("open"),
            PCWSTR(exe.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (result.0 as usize) <= 32 {
        tracing::warn!(
            code = result.0 as usize,
            "ShellExecuteW failed to launch OccluView"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::quoted_path_parameter;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;

    #[test]
    fn preview_open_quotes_an_unpaired_surrogate_path_without_replacing_units() {
        let name = OsString::from_wide(&[0xD800, 0x2E, 0x6F, 0x62, 0x6A]);
        let params = quoted_path_parameter(&PathBuf::from(name));
        let wide: &[u16] = &params;
        assert_eq!(wide, &[0x22, 0xD800, 0x2E, 0x6F, 0x62, 0x6A, 0x22][..]);
    }
}
