//! Launches the sibling occluview executable for Open with, quoting arbitrary UTF-16 paths.
//! Resolution and ShellExecuteW failures are logged rather than returned.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use super::module::own_unpinned_dll_module;

fn resolve_app_exe() -> Option<HSTRING> {
    let module = own_unpinned_dll_module().ok()?;

    let mut buffer = [0u16; 1024];
    // SAFETY: `module` is the DLL handle; `buffer` is a valid write region.
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    if len == 0 || len >= buffer.len() {
        return None;
    }
    let dll_path = HSTRING::from_wide(&buffer[..len]);
    super::sibling_path(&dll_path, crate::APP_EXE_NAME)
}

fn quoted_path_parameter(path: &Path) -> HSTRING {
    let mut wide = Vec::with_capacity(path.as_os_str().len() + 2);
    wide.push(u16::from(b'"'));
    wide.extend(path.as_os_str().encode_wide());
    wide.push(u16::from(b'"'));
    HSTRING::from_wide(&wide)
}

/// Open `path` in occluview.exe beside this DLL; failures are logged, not returned.
pub(super) fn launch_in_app(hwnd: HWND, path: &Path) {
    let Some(exe) = resolve_app_exe() else {
        tracing::warn!("could not resolve occluview.exe next to the shell DLL");
        return;
    };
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
}
