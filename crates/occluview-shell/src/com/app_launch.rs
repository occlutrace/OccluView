use std::path::Path;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::module::own_unpinned_dll_module;

/// Resolve `occluview.exe` sitting next to this shell DLL.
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

/// Replace the file name of `path` with `filename`, keeping the directory.
fn sibling_file(path: &HSTRING, filename: &str) -> Option<HSTRING> {
    let wide: &[u16] = path;
    let sep = wide.iter().rposition(|&c| c == u16::from(b'\\'))?;
    let mut full: Vec<u16> = wide[..=sep].to_vec();
    full.extend(filename.encode_utf16());
    Some(HSTRING::from_wide(&full))
}

/// Launch this shell's companion application on `path`.
pub(super) fn launch_in_app(hwnd: HWND, path: &Path) {
    let Some(exe) = resolve_app_exe() else {
        tracing::warn!("could not resolve occluview.exe next to the shell DLL");
        return;
    };
    // The app has no `--edit` verb: its parser treats an unknown argument as a
    // file path, so this launch carries only the file.
    let params = HSTRING::from(format!("\"{}\"", path.display()));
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
