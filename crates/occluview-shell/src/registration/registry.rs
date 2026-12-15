use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CLASSES_ROOT, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_SZ,
    REG_VALUE_TYPE,
};

/// Owned registry key handle closed on drop.
pub(super) struct RegistryKey(HKEY);

impl RegistryKey {
    /// Raw handle valid until this guard is dropped.
    pub(super) const fn raw(&self) -> HKEY {
        self.0
    }
}

impl Drop for RegistryKey {
    fn drop(&mut self) {
        // SAFETY: this guard owns the handle returned by a successful open/create.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

// Missing keys and values are success on unregister paths.
const ERROR_SUCCESS: u32 = 0;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_PATH_NOT_FOUND: u32 = 3;
const MAX_STRING_VALUE_BYTES: u32 = 128 * 1024;

pub(super) fn create_key(subkey: &HSTRING) -> windows::core::Result<RegistryKey> {
    create_key_at(HKEY_CLASSES_ROOT, subkey)
}

pub(super) fn create_key_at(root: HKEY, subkey: &HSTRING) -> windows::core::Result<RegistryKey> {
    let mut hkey = HKEY::default();
    // SAFETY: `hkey` is a stack out-param; `subkey` is a valid PCWSTR.
    let r = unsafe { RegCreateKeyW(root, PCWSTR(subkey.as_ptr()), &mut hkey) };
    if r.0 == ERROR_SUCCESS {
        Ok(RegistryKey(hkey))
    } else {
        Err(r.into())
    }
}

fn open_key_for_value_update_at(
    root: HKEY,
    subkey: &HSTRING,
) -> windows::core::Result<Option<RegistryKey>> {
    let mut hkey = HKEY::default();
    // SAFETY: `hkey` is a valid out-param; `subkey` is a valid PCWSTR.
    let r = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if r.0 == ERROR_SUCCESS {
        Ok(Some(RegistryKey(hkey)))
    } else if r.0 == ERROR_FILE_NOT_FOUND || r.0 == ERROR_PATH_NOT_FOUND {
        Ok(None)
    } else {
        Err(r.into())
    }
}

pub(super) fn set_string(
    hkey: HKEY,
    name: Option<&HSTRING>,
    value: &HSTRING,
) -> windows::core::Result<()> {
    let name_pcwstr = value_name_pcwstr(name);
    // Include the trailing NUL wide char in the byte length.
    let units: &[u16] = value;
    let byte_len = (units.len() + 1) * 2;
    // SAFETY: `value`'s buffer is valid for byte_len bytes; the trailing NUL is in HSTRING's allocation.
    let r = unsafe {
        RegSetValueExW(
            hkey,
            name_pcwstr,
            None,
            REG_SZ,
            Some(std::slice::from_raw_parts(
                units.as_ptr().cast::<u8>(),
                byte_len,
            )),
        )
    };
    if r.0 == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(r.into())
    }
}

pub(super) fn set_dword(hkey: HKEY, name: &HSTRING, value: u32) -> windows::core::Result<()> {
    let bytes = value.to_le_bytes();
    // SAFETY: `bytes` is exactly four bytes, as required for REG_DWORD.
    let r = unsafe { RegSetValueExW(hkey, PCWSTR(name.as_ptr()), None, REG_DWORD, Some(&bytes)) };
    if r.0 == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(r.into())
    }
}

pub(super) fn delete_value(subkey: &HSTRING, name: Option<&HSTRING>) -> windows::core::Result<()> {
    delete_value_at(HKEY_CLASSES_ROOT, subkey, name)
}

pub(super) fn delete_value_at(
    root: HKEY,
    subkey: &HSTRING,
    name: Option<&HSTRING>,
) -> windows::core::Result<()> {
    let Some(hkey) = open_key_for_value_update_at(root, subkey)? else {
        return Ok(());
    };
    delete_value_from_key(hkey.raw(), name)
}

pub(super) fn delete_value_if_matches(
    subkey: &HSTRING,
    name: Option<&HSTRING>,
    expected: &HSTRING,
) -> windows::core::Result<()> {
    delete_value_if_matches_at(HKEY_CLASSES_ROOT, subkey, name, expected)
}

fn delete_value_if_matches_at(
    root: HKEY,
    subkey: &HSTRING,
    name: Option<&HSTRING>,
    expected: &HSTRING,
) -> windows::core::Result<()> {
    let Some(hkey) = open_key_for_value_update_at(root, subkey)? else {
        return Ok(());
    };
    let current = query_string_value(hkey.raw(), name)?;
    if current.as_ref().is_some_and(|value| value == expected) {
        delete_value_from_key(hkey.raw(), name)
    } else {
        Ok(())
    }
}

/// Delete the default value when `matches` selects it; a missing key is success.
pub(super) fn delete_default_value_if(
    subkey: &HSTRING,
    matches: impl FnOnce(&HSTRING) -> bool,
) -> windows::core::Result<()> {
    delete_default_value_if_at(HKEY_CLASSES_ROOT, subkey, matches)
}

fn delete_default_value_if_at(
    root: HKEY,
    subkey: &HSTRING,
    matches: impl FnOnce(&HSTRING) -> bool,
) -> windows::core::Result<()> {
    let Some(hkey) = open_key_for_value_update_at(root, subkey)? else {
        return Ok(());
    };
    let current = query_string_value(hkey.raw(), None)?;
    if current.as_ref().is_some_and(matches) {
        delete_value_from_key(hkey.raw(), None)
    } else {
        Ok(())
    }
}

/// Delete one value; a value that is already gone is success.
fn delete_value_from_key(hkey: HKEY, name: Option<&HSTRING>) -> windows::core::Result<()> {
    let name_pcwstr = value_name_pcwstr(name);
    // SAFETY: `hkey` is open and `name_pcwstr` is null or a live HSTRING pointer.
    let r = unsafe { RegDeleteValueW(hkey, name_pcwstr) };
    if r.0 == ERROR_SUCCESS || r.0 == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(r.into())
    }
}

pub(super) fn key_default_matches(
    subkey: &HSTRING,
    expected: &HSTRING,
) -> windows::core::Result<bool> {
    key_default_matches_at(HKEY_CLASSES_ROOT, subkey, expected)
}

fn key_default_matches_at(
    root: HKEY,
    subkey: &HSTRING,
    expected: &HSTRING,
) -> windows::core::Result<bool> {
    let Some(hkey) = open_key_for_value_update_at(root, subkey)? else {
        return Ok(false);
    };
    let current = query_string_value(hkey.raw(), None)?;
    Ok(current.as_ref().is_some_and(|value| value == expected))
}

fn query_string_value(
    hkey: HKEY,
    name: Option<&HSTRING>,
) -> windows::core::Result<Option<HSTRING>> {
    let name_pcwstr = value_name_pcwstr(name);
    let mut value_type = REG_VALUE_TYPE::default();
    let mut byte_len = 0u32;
    // SAFETY: first query asks Windows for required buffer length.
    let r = unsafe {
        RegQueryValueExW(
            hkey,
            name_pcwstr,
            None,
            Some(&mut value_type),
            None,
            Some(&mut byte_len),
        )
    };
    if r.0 == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if r.0 != ERROR_SUCCESS {
        return Err(r.into());
    }
    if value_type != REG_SZ || byte_len == 0 {
        return Ok(None);
    }
    if byte_len > MAX_STRING_VALUE_BYTES {
        return Ok(None);
    }

    let mut bytes = vec![0u8; byte_len as usize];
    // SAFETY: `bytes` is allocated to the byte length Windows just reported.
    let r = unsafe {
        RegQueryValueExW(
            hkey,
            name_pcwstr,
            None,
            Some(&mut value_type),
            Some(bytes.as_mut_ptr()),
            Some(&mut byte_len),
        )
    };
    if r.0 != ERROR_SUCCESS {
        return Err(r.into());
    }
    let (wide_bytes, _) = bytes.as_chunks::<2>();
    let mut wide = wide_bytes
        .iter()
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect::<Vec<_>>();
    while wide.last().copied() == Some(0) {
        let _ = wide.pop();
    }
    Ok(Some(HSTRING::from_wide(&wide)))
}

fn value_name_pcwstr(name: Option<&HSTRING>) -> PCWSTR {
    match name {
        Some(value) => PCWSTR(value.as_ptr()),
        None => PCWSTR::null(),
    }
}

pub(super) fn delete_tree(subkey: &HSTRING) -> windows::core::Result<()> {
    delete_tree_at(HKEY_CLASSES_ROOT, subkey)
}

fn delete_tree_at(root: HKEY, subkey: &HSTRING) -> windows::core::Result<()> {
    // SAFETY: `subkey` is a valid PCWSTR; RegDeleteTreeW removes the key and its subkeys.
    let r = unsafe { RegDeleteTreeW(root, PCWSTR(subkey.as_ptr())) };
    if r.0 == ERROR_SUCCESS || r.0 == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(r.into())
    }
}

#[cfg(test)]
mod tests;
