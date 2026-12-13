use super::paths::{path_exists, sibling_path, utf16_to_string};
use super::registry::{
    create_key, delete_tree, delete_value, delete_value_if_matches, key_default_matches,
    open_key_for_value_update, query_string_value, set_dword, set_string, ERROR_FILE_NOT_FOUND,
    ERROR_SUCCESS,
};
use crate::com::{OCCLUVIEW_PREVIEW_CLSID, OCCLUVIEW_THUMBNAIL_CLSID};
use crate::{PREVIEW_HANDLER_CATEGORY, THUMBNAIL_PROVIDER_CATEGORY};
use windows::core::{h, HSTRING, PCWSTR};
use windows::Win32::System::Registry::RegDeleteValueW;

/// Legacy ProgID prefix, used only by unregister cleanup.
pub(super) const LEGACY_OCCLUVIEW_PROGID: &str = "OccluView.Mesh";

/// Register `HKCR\.{ext}\ShellEx\{category}` -> our CLSID.
pub(super) fn register_extension(ext: &str, our_clsid: &HSTRING) -> windows::core::Result<()> {
    let key_path = HSTRING::from(format!(".{ext}\\ShellEx\\{THUMBNAIL_PROVIDER_CATEGORY}"));
    let hk = create_key(&key_path)?;
    set_string(hk.raw(), None, our_clsid)?;
    Ok(())
}

pub(super) fn register_preview_extension(
    ext: &str,
    preview_clsid: &HSTRING,
) -> windows::core::Result<()> {
    let key_path = HSTRING::from(format!(".{ext}\\ShellEx\\{PREVIEW_HANDLER_CATEGORY}"));
    let hk = create_key(&key_path)?;
    set_string(hk.raw(), None, preview_clsid)?;
    Ok(())
}

pub(super) fn register_system_extension(
    ext: &str,
    our_clsid: &HSTRING,
) -> windows::core::Result<()> {
    let key_path = system_file_association_shell_ex_key(ext, THUMBNAIL_PROVIDER_CATEGORY);
    let hk = create_key(&key_path)?;
    set_string(hk.raw(), None, our_clsid)?;
    Ok(())
}

pub(super) fn register_system_preview_extension(
    ext: &str,
    preview_clsid: &HSTRING,
) -> windows::core::Result<()> {
    let key_path = system_file_association_shell_ex_key(ext, PREVIEW_HANDLER_CATEGORY);
    let hk = create_key(&key_path)?;
    set_string(hk.raw(), None, preview_clsid)?;
    Ok(())
}

/// Clear the thumbnail-handler default value only when it still points at us.
pub(super) fn unregister_extension(ext: &str) -> windows::core::Result<()> {
    let key_path = HSTRING::from(format!(".{ext}\\ShellEx\\{THUMBNAIL_PROVIDER_CATEGORY}"));
    let our_clsid = HSTRING::from(OCCLUVIEW_THUMBNAIL_CLSID);
    delete_value_if_matches(&key_path, None, &our_clsid)
}

pub(super) fn unregister_preview_extension(ext: &str) -> windows::core::Result<()> {
    let key_path = HSTRING::from(format!(".{ext}\\ShellEx\\{PREVIEW_HANDLER_CATEGORY}"));
    let preview_clsid = HSTRING::from(OCCLUVIEW_PREVIEW_CLSID);
    delete_value_if_matches(&key_path, None, &preview_clsid)
}

pub(super) fn unregister_system_extension(ext: &str) -> windows::core::Result<()> {
    let key_path = system_file_association_shell_ex_key(ext, THUMBNAIL_PROVIDER_CATEGORY);
    let our_clsid = HSTRING::from(OCCLUVIEW_THUMBNAIL_CLSID);
    delete_value_if_matches(&key_path, None, &our_clsid)
}

pub(super) fn unregister_system_preview_extension(ext: &str) -> windows::core::Result<()> {
    let key_path = system_file_association_shell_ex_key(ext, PREVIEW_HANDLER_CATEGORY);
    let preview_clsid = HSTRING::from(OCCLUVIEW_PREVIEW_CLSID);
    delete_value_if_matches(&key_path, None, &preview_clsid)
}

/// Register the per-format ProgID with `shell\open\command` and `DefaultIcon`.
pub(super) fn register_progid(ext: &str, app_path: &HSTRING) -> windows::core::Result<()> {
    let progid_string = format_progid(ext);
    let progid = HSTRING::from(&progid_string);
    // Top-level: friendly name.
    let hk = create_key(&progid)?;
    let type_name = HSTRING::from(format_file_type_name(ext));
    set_string(hk.raw(), None, &type_name)?;
    set_string(hk.raw(), Some(h!("FriendlyTypeName")), &type_name)?;
    set_dword(hk.raw(), h!("ThumbnailCutoff"), 1)?;
    set_string(hk.raw(), Some(h!("TypeOverlay")), &HSTRING::new())?;

    let our_clsid = HSTRING::from(OCCLUVIEW_THUMBNAIL_CLSID);
    let preview_clsid = HSTRING::from(OCCLUVIEW_PREVIEW_CLSID);
    register_progid_thumbnail_handler(&progid_string, &our_clsid)?;
    register_progid_preview_handler(&progid_string, &preview_clsid)?;

    // DefaultIcon: installed `occluview-3d.ico` when present, otherwise the exe
    // icon so manual regsvr32 from a raw build directory still has an icon.
    let icon_key = HSTRING::from(format!("{progid_string}\\DefaultIcon"));
    let hk = create_key(&icon_key)?;
    let icon_val = format_icon_value(app_path);
    set_string(hk.raw(), None, &icon_val)?;

    // shell\open\command: "<app.exe>" "%1"
    let cmd_key = HSTRING::from(format!("{progid_string}\\shell\\open\\command"));
    let hk = create_key(&cmd_key)?;
    let cmd_val = HSTRING::from(format!("\"{}\" \"%1\"", utf16_to_string(app_path)));
    set_string(hk.raw(), None, &cmd_val)?;
    Ok(())
}

/// Register direct extension fallback values used when Windows has no
/// protected per-user default for the extension. Windows owns the UserChoice
/// value.
pub(super) fn register_extension_fallback(
    ext: &str,
    app_path: &HSTRING,
) -> windows::core::Result<()> {
    let dot_ext = HSTRING::from(format!(".{ext}"));
    let progid = HSTRING::from(format_progid(ext));
    let hk = create_key(&dot_ext)?;
    set_string(hk.raw(), None, &progid)?;
    set_dword(hk.raw(), h!("ThumbnailCutoff"), 1)?;
    set_string(hk.raw(), Some(h!("TypeOverlay")), &HSTRING::new())?;

    let icon_key = HSTRING::from(format!(".{ext}\\DefaultIcon"));
    let hk = create_key(&icon_key)?;
    let icon_val = format_icon_value(app_path);
    set_string(hk.raw(), None, &icon_val)?;
    Ok(())
}

pub(super) fn register_progid_thumbnail_handler(
    progid: &str,
    our_clsid: &HSTRING,
) -> windows::core::Result<()> {
    let key_path = HSTRING::from(format!("{progid}\\ShellEx\\{THUMBNAIL_PROVIDER_CATEGORY}"));
    let hk = create_key(&key_path)?;
    set_string(hk.raw(), None, our_clsid)?;
    Ok(())
}

pub(super) fn register_progid_preview_handler(
    progid: &str,
    preview_clsid: &HSTRING,
) -> windows::core::Result<()> {
    let key_path = HSTRING::from(format!("{progid}\\ShellEx\\{PREVIEW_HANDLER_CATEGORY}"));
    let hk = create_key(&key_path)?;
    set_string(hk.raw(), None, preview_clsid)?;
    Ok(())
}

/// Remove only extension fallback values that still point to OccluView.
pub(super) fn unregister_extension_fallback(
    ext: &str,
    app_path: Option<&HSTRING>,
) -> windows::core::Result<()> {
    let dot_ext = HSTRING::from(format!(".{ext}"));
    let progid = HSTRING::from(format_progid(ext));
    let owns_extension_fallback = key_default_matches(&dot_ext, &progid)?;
    if owns_extension_fallback {
        delete_value(&dot_ext, Some(h!("ThumbnailCutoff")))?;
        delete_value(&dot_ext, Some(h!("TypeOverlay")))?;
    }
    delete_value_if_matches(&dot_ext, None, &progid)?;
    let icon_key = HSTRING::from(format!(".{ext}\\DefaultIcon"));
    if let Some(app_path) = app_path {
        let icon_val = format_icon_value(app_path);
        delete_value_if_matches(&icon_key, None, &icon_val)?;
    } else {
        delete_default_icon_if_occluview(&icon_key)?;
    }
    Ok(())
}

/// Remove the ProgID entirely (cascades to DefaultIcon, shell\open\command).
pub(super) fn unregister_progid(ext: &str) -> windows::core::Result<()> {
    let progid = HSTRING::from(format_progid(ext));
    delete_tree(&progid)?;
    let legacy = HSTRING::from(format_legacy_progid(ext));
    delete_tree(&legacy)
}

/// Register `HKCR\.{ext}\OpenWithProgids` with the ProgID as a named value.
/// The value data is empty string; the shell keys on the value *name*.
pub(super) fn register_open_with(ext: &str) -> windows::core::Result<()> {
    let progid = HSTRING::from(format_progid(ext));
    let key_path = HSTRING::from(format!(".{ext}\\OpenWithProgids"));
    let hk = create_key(&key_path)?;
    let empty = HSTRING::new();
    set_string(hk.raw(), Some(&progid), &empty)?;
    Ok(())
}

/// Remove only OccluView's named value from `HKCR\.{ext}\OpenWithProgids`.
pub(super) fn unregister_open_with(ext: &str) -> windows::core::Result<()> {
    let key_path = HSTRING::from(format!(".{ext}\\OpenWithProgids"));
    let progid = HSTRING::from(format_progid(ext));
    delete_value(&key_path, Some(&progid))?;
    let legacy_format = HSTRING::from(format_legacy_progid(ext));
    delete_value(&key_path, Some(&legacy_format))?;
    let legacy = HSTRING::from(LEGACY_OCCLUVIEW_PROGID);
    delete_value(&key_path, Some(&legacy))
}

/// ProgID for one extension, e.g. `MeshFile.STL`.
fn format_progid(ext: &str) -> String {
    format!("MeshFile.{}", ext.to_ascii_uppercase())
}

fn format_legacy_progid(ext: &str) -> String {
    format!("{LEGACY_OCCLUVIEW_PROGID}.{}", ext.to_ascii_uppercase())
}

fn system_file_association_shell_ex_key(ext: &str, category: &str) -> HSTRING {
    HSTRING::from(format!(
        "SystemFileAssociations\\.{ext}\\ShellEx\\{category}"
    ))
}

fn format_file_type_name(ext: &str) -> String {
    format!("{} File", ext.to_ascii_uppercase())
}

fn format_icon_value(app_path: &HSTRING) -> HSTRING {
    HSTRING::from(
        sibling_path(app_path, "occluview-3d.ico")
            .filter(path_exists)
            .map_or_else(
                || format!("{},0", utf16_to_string(app_path)),
                |icon_path| utf16_to_string(&icon_path),
            ),
    )
}

fn delete_default_icon_if_occluview(subkey: &HSTRING) -> windows::core::Result<()> {
    let Some(hkey) = open_key_for_value_update(subkey)? else {
        return Ok(());
    };
    let current = query_string_value(hkey.raw(), None)?;
    if current
        .as_ref()
        .is_some_and(is_occluview_default_icon_value)
    {
        // SAFETY: `hkey` is open and a null value name deletes the default value.
        let r = unsafe { RegDeleteValueW(hkey.raw(), PCWSTR::null()) };
        if r.0 == ERROR_SUCCESS || r.0 == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(r.into())
        }
    } else {
        Ok(())
    }
}

fn is_occluview_default_icon_value(value: &HSTRING) -> bool {
    let normalized = utf16_to_string(value)
        .replace('/', "\\")
        .to_ascii_lowercase();
    let executable = normalized.strip_suffix(",0").unwrap_or(&normalized);
    normalized.ends_with("\\occluview\\occluview-3d.ico")
        || executable.ends_with("\\occluview\\occluview.exe")
}

#[cfg(test)]
mod tests;
