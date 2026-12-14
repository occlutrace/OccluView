use windows::core::{h, HSTRING};

use super::paths::{path_exists, sibling_path, utf16_to_string};
use super::registry::{
    create_key, delete_default_value_if, delete_tree, delete_value, delete_value_if_matches,
    key_default_matches, set_dword, set_string,
};
use crate::com::{OCCLUVIEW_PREVIEW_CLSID, OCCLUVIEW_THUMBNAIL_CLSID};
use crate::{APP_EXE_NAME, PREVIEW_HANDLER_CATEGORY, THUMBNAIL_PROVIDER_CATEGORY};

pub(super) const LEGACY_OCCLUVIEW_PROGID: &str = "OccluView.Mesh";

fn set_handler_clsid(key_path: HSTRING, clsid: &HSTRING) -> windows::core::Result<()> {
    let hk = create_key(&key_path)?;
    set_string(hk.raw(), None, clsid)
}

pub(super) fn register_extension(ext: &str, our_clsid: &HSTRING) -> windows::core::Result<()> {
    set_handler_clsid(
        HSTRING::from(format!(".{ext}\\ShellEx\\{THUMBNAIL_PROVIDER_CATEGORY}")),
        our_clsid,
    )
}

pub(super) fn register_preview_extension(
    ext: &str,
    preview_clsid: &HSTRING,
) -> windows::core::Result<()> {
    set_handler_clsid(
        HSTRING::from(format!(".{ext}\\ShellEx\\{PREVIEW_HANDLER_CATEGORY}")),
        preview_clsid,
    )
}

pub(super) fn register_system_extension(
    ext: &str,
    our_clsid: &HSTRING,
) -> windows::core::Result<()> {
    set_handler_clsid(
        system_file_association_shell_ex_key(ext, THUMBNAIL_PROVIDER_CATEGORY),
        our_clsid,
    )
}

pub(super) fn register_system_preview_extension(
    ext: &str,
    preview_clsid: &HSTRING,
) -> windows::core::Result<()> {
    set_handler_clsid(
        system_file_association_shell_ex_key(ext, PREVIEW_HANDLER_CATEGORY),
        preview_clsid,
    )
}

fn clear_handler_clsid(key_path: HSTRING, clsid: &str) -> windows::core::Result<()> {
    delete_value_if_matches(&key_path, None, &HSTRING::from(clsid))
}

/// Clear the thumbnail-handler default value only when it still points at us.
pub(super) fn unregister_extension(ext: &str) -> windows::core::Result<()> {
    clear_handler_clsid(
        HSTRING::from(format!(".{ext}\\ShellEx\\{THUMBNAIL_PROVIDER_CATEGORY}")),
        OCCLUVIEW_THUMBNAIL_CLSID,
    )
}

pub(super) fn unregister_preview_extension(ext: &str) -> windows::core::Result<()> {
    clear_handler_clsid(
        HSTRING::from(format!(".{ext}\\ShellEx\\{PREVIEW_HANDLER_CATEGORY}")),
        OCCLUVIEW_PREVIEW_CLSID,
    )
}

pub(super) fn unregister_system_extension(ext: &str) -> windows::core::Result<()> {
    clear_handler_clsid(
        system_file_association_shell_ex_key(ext, THUMBNAIL_PROVIDER_CATEGORY),
        OCCLUVIEW_THUMBNAIL_CLSID,
    )
}

pub(super) fn unregister_system_preview_extension(ext: &str) -> windows::core::Result<()> {
    clear_handler_clsid(
        system_file_association_shell_ex_key(ext, PREVIEW_HANDLER_CATEGORY),
        OCCLUVIEW_PREVIEW_CLSID,
    )
}

pub(super) fn register_progid(ext: &str, app_path: &HSTRING) -> windows::core::Result<()> {
    let progid_string = format_progid(ext);
    let progid = HSTRING::from(&progid_string);
    let hk = create_key(&progid)?;
    let type_name = HSTRING::from(format_file_type_name(ext));
    set_string(hk.raw(), None, &type_name)?;
    set_string(hk.raw(), Some(h!("FriendlyTypeName")), &type_name)?;
    set_dword(hk.raw(), h!("ThumbnailCutoff"), 1)?;
    set_string(hk.raw(), Some(h!("TypeOverlay")), &HSTRING::new())?;

    let our_clsid = HSTRING::from(OCCLUVIEW_THUMBNAIL_CLSID);
    let preview_clsid = HSTRING::from(OCCLUVIEW_PREVIEW_CLSID);
    set_handler_clsid(
        HSTRING::from(format!("{progid}\\ShellEx\\{THUMBNAIL_PROVIDER_CATEGORY}")),
        &our_clsid,
    )?;
    set_handler_clsid(
        HSTRING::from(format!("{progid}\\ShellEx\\{PREVIEW_HANDLER_CATEGORY}")),
        &preview_clsid,
    )?;

    // Falls back to the exe icon when the .ico is absent, so a raw build still has one.
    let icon_key = HSTRING::from(format!("{progid_string}\\DefaultIcon"));
    let hk = create_key(&icon_key)?;
    let icon_val = format_icon_value(app_path);
    set_string(hk.raw(), None, &icon_val)?;

    let cmd_key = HSTRING::from(format!("{progid_string}\\shell\\open\\command"));
    let hk = create_key(&cmd_key)?;
    let cmd_val = format_open_command(app_path);
    set_string(hk.raw(), None, &cmd_val)?;
    Ok(())
}

/// Register direct extension fallback values; Windows owns `UserChoice`.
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

pub(super) fn unregister_extension_fallback(
    ext: &str,
    app_path: Option<&HSTRING>,
    dll_path: &HSTRING,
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
        delete_default_icon_if_occluview(&icon_key, dll_path)?;
    }
    Ok(())
}

pub(super) fn unregister_progid(ext: &str) -> windows::core::Result<()> {
    let progid = HSTRING::from(format_progid(ext));
    delete_tree(&progid)?;
    let legacy = HSTRING::from(format_legacy_progid(ext));
    delete_tree(&legacy)
}

/// Register the ProgID in `OpenWithProgids`; the shell keys on the value name.
pub(super) fn register_open_with(ext: &str) -> windows::core::Result<()> {
    let progid = HSTRING::from(format_progid(ext));
    let key_path = HSTRING::from(format!(".{ext}\\OpenWithProgids"));
    let hk = create_key(&key_path)?;
    let empty = HSTRING::new();
    set_string(hk.raw(), Some(&progid), &empty)?;
    Ok(())
}

pub(super) fn unregister_open_with(ext: &str) -> windows::core::Result<()> {
    let key_path = HSTRING::from(format!(".{ext}\\OpenWithProgids"));
    let progid = HSTRING::from(format_progid(ext));
    delete_value(&key_path, Some(&progid))?;
    let legacy_format = HSTRING::from(format_legacy_progid(ext));
    delete_value(&key_path, Some(&legacy_format))?;
    let legacy = HSTRING::from(LEGACY_OCCLUVIEW_PROGID);
    delete_value(&key_path, Some(&legacy))
}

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

/// Default icon value: the sibling `occluview-3d.ico` if present, else `app.exe,0`.
fn format_icon_value(app_path: &HSTRING) -> HSTRING {
    if let Some(icon_path) = sibling_path(app_path, "occluview-3d.ico").filter(path_exists) {
        return icon_path;
    }
    let wide: &[u16] = app_path;
    let mut value = wide.to_vec();
    value.extend(",0".encode_utf16());
    HSTRING::from_wide(&value)
}

/// `"<app_path>" "%1"` with the path kept in UTF-16.
fn format_open_command(app_path: &HSTRING) -> HSTRING {
    let wide: &[u16] = app_path;
    let mut command = Vec::with_capacity(wide.len() + 7);
    command.push(u16::from(b'"'));
    command.extend_from_slice(wide);
    command.push(u16::from(b'"'));
    command.extend(" \"%1\"".encode_utf16());
    HSTRING::from_wide(&command)
}

fn delete_default_icon_if_occluview(
    subkey: &HSTRING,
    dll_path: &HSTRING,
) -> windows::core::Result<()> {
    delete_default_value_if(subkey, |value| {
        is_occluview_default_icon_value(value) || is_registered_icon_value(value, dll_path)
    })
}

fn is_occluview_default_icon_value(value: &HSTRING) -> bool {
    let normalized = utf16_to_string(value)
        .replace('/', "\\")
        .to_ascii_lowercase();
    let path_without_index = normalized.strip_suffix(",0").unwrap_or(&normalized);
    path_without_index.ends_with("\\occluview\\occluview-3d.ico")
        || path_without_index.ends_with("\\occluview\\occluview.exe")
}

/// True when `value` is an icon or executable path this DLL's own directory registers.
fn is_registered_icon_value(value: &HSTRING, dll_path: &HSTRING) -> bool {
    let normalized = utf16_to_string(value)
        .replace('/', "\\")
        .to_ascii_lowercase();
    let executable = normalized.strip_suffix(",0").unwrap_or(&normalized);
    ["occluview-3d.ico", APP_EXE_NAME].iter().any(|name| {
        sibling_path(dll_path, name).is_some_and(|expected| {
            let expected = utf16_to_string(&expected)
                .replace('/', "\\")
                .to_ascii_lowercase();
            normalized == expected || executable == expected
        })
    })
}

#[cfg(test)]
mod tests;
