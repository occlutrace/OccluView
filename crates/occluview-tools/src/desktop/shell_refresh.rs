//! Refresh the registered mesh type names and tell the shell the associations changed.
#![allow(
    unsafe_code,
    reason = "Registry writes and SHChangeNotify are FFI with a SAFETY note per block."
)]

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegOpenKeyExW,
    RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HRESULT, HSTRING, PCWSTR, h};

/// Rewrite owned mesh type names under HKCU and HKLM and broadcast `SHCNE_ASSOCCHANGED`;
/// absent or unwritable keys are skipped.
pub fn notify_shell_associations_changed() {
    refresh_owned_type_names();
    // SAFETY: SHChangeNotify accepts null item pointers for SHCNE_ASSOCCHANGED.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

fn refresh_owned_type_names() {
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let formats = ["STL", "PLY", "OBJ", "OFF", "GLB"];
        let mut labels = Vec::new();
        for format in formats {
            for prefix in ["MeshFile", "OccluView.Mesh"] {
                labels.push((format!("{prefix}.{format}"), format!("{format} File"), true));
            }
        }
        labels.push(("OccluView.Mesh".into(), "3D Model".into(), true));
        labels.push((
            "Applications\\occluview.exe".into(),
            "3D Model".into(),
            false,
        ));
        for (progid, label, replace_default) in labels {
            let path = HSTRING::from(format!("Software\\Classes\\{progid}"));
            let mut key = HKEY::default();
            // SAFETY: valid path and output handle; existing owned keys only.
            let status = unsafe { RegOpenKeyExW(root, &path, None, KEY_SET_VALUE, &raw mut key) };
            if status.0 != 0 {
                continue;
            }
            let label: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: label remains live; the byte slice includes its NUL.
            let bytes =
                unsafe { std::slice::from_raw_parts(label.as_ptr().cast::<u8>(), label.len() * 2) };
            // Shell type-name refresh is best effort; a failed write is skipped.
            // SAFETY: key is open for writing, name and value are valid.
            let written =
                unsafe { RegSetValueExW(key, h!("FriendlyTypeName"), None, REG_SZ, Some(bytes)) };
            drop(HRESULT::from_win32(written.0).ok());
            if replace_default {
                // Best-effort write; the existing default description stays on failure.
                // SAFETY: a null value name writes the default description.
                let written =
                    unsafe { RegSetValueExW(key, PCWSTR::null(), None, REG_SZ, Some(bytes)) };
                drop(HRESULT::from_win32(written.0).ok());
            }
            // Win32 cleanup return intentionally ignored.
            // SAFETY: this function owns the opened handle.
            let closed = unsafe { RegCloseKey(key) };
            drop(HRESULT::from_win32(closed.0).ok());
        }
    }
}
