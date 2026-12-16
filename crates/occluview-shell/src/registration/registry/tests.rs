//! Tests for registry key ownership, string and DWORD values, and guarded deletion.

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_INVALID_HANDLE, SetLastError};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

use super::*;

#[test]
fn registry_errors_use_the_returned_win32_code() {
    // SAFETY: this only sets this test thread's last-error value.
    unsafe { SetLastError(ERROR_ACCESS_DENIED) };
    let error = set_string(HKEY::default(), None, &HSTRING::from("value"))
        .expect_err("invalid registry handle");
    assert_eq!(
        error.code(),
        windows::core::HRESULT::from_win32(ERROR_INVALID_HANDLE.0)
    );
}

#[test]
fn owned_registry_keys_close_after_scope() {
    let name = HSTRING::from(format!(
        "Software\\OccluViewHandleTest-{}",
        std::process::id()
    ));
    let key = create_key_at(HKEY_CURRENT_USER, &name).expect("test key");
    let raw = key.raw();
    set_string(raw, None, &HSTRING::from("value")).expect("write");
    drop(key);
    let error = query_string_value(raw, None).expect_err("closed handle");
    assert_eq!(
        error.code(),
        windows::core::HRESULT::from_win32(ERROR_INVALID_HANDLE.0)
    );
    delete_tree_at(HKEY_CURRENT_USER, &name).expect("remove test key");
}

#[test]
fn string_values_round_trip_and_dword_values_are_not_strings() {
    let name = HSTRING::from(format!(
        "Software\\OccluViewValueTest-{}",
        std::process::id()
    ));
    let key = create_key_at(HKEY_CURRENT_USER, &name).expect("test key");
    set_string(key.raw(), None, &HSTRING::from("value with spaces")).expect("write default");
    set_string(
        key.raw(),
        Some(&HSTRING::from("named")),
        &HSTRING::from("named value"),
    )
    .expect("write named");
    set_dword(key.raw(), &HSTRING::from("dword"), 7).expect("write dword");

    assert_eq!(
        query_string_value(key.raw(), None).expect("read default"),
        Some(HSTRING::from("value with spaces"))
    );
    assert_eq!(
        query_string_value(key.raw(), Some(&HSTRING::from("named"))).expect("read named"),
        Some(HSTRING::from("named value"))
    );
    assert_eq!(
        query_string_value(key.raw(), Some(&HSTRING::from("dword"))).expect("read dword"),
        None
    );
    assert_eq!(
        query_string_value(key.raw(), Some(&HSTRING::from("missing"))).expect("read missing"),
        None
    );

    drop(key);
    delete_tree_at(HKEY_CURRENT_USER, &name).expect("remove test key");
}

#[test]
fn registry_value_guards_delete_only_matching_values() {
    let name = HSTRING::from(format!(
        "Software\\OccluViewGuardTest-{}",
        std::process::id()
    ));
    let key = create_key_at(HKEY_CURRENT_USER, &name).expect("test key");
    let matched = HSTRING::from("OccluView matched");
    let foreign = HSTRING::from("Foreign handler");

    set_string(key.raw(), None, &foreign).expect("write default");
    set_string(key.raw(), Some(&HSTRING::from("handler")), &matched).expect("write handler");
    assert!(!key_default_matches_at(HKEY_CURRENT_USER, &name, &matched).expect("query default"));
    delete_default_value_if_at(HKEY_CURRENT_USER, &name, |value| value == &matched)
        .expect("guarded default delete");
    delete_value_if_matches_at(
        HKEY_CURRENT_USER,
        &name,
        Some(&HSTRING::from("handler")),
        &foreign,
    )
    .expect("guarded named delete");
    assert_eq!(
        query_string_value(key.raw(), None).expect("read default"),
        Some(foreign.clone())
    );
    assert_eq!(
        query_string_value(key.raw(), Some(&HSTRING::from("handler"))).expect("read handler"),
        Some(matched.clone())
    );

    set_string(key.raw(), None, &matched).expect("write matching default");
    assert!(key_default_matches_at(HKEY_CURRENT_USER, &name, &matched).expect("query default"));
    delete_default_value_if_at(HKEY_CURRENT_USER, &name, |value| value == &matched)
        .expect("delete default");
    delete_value_if_matches_at(
        HKEY_CURRENT_USER,
        &name,
        Some(&HSTRING::from("handler")),
        &matched,
    )
    .expect("delete handler");
    assert_eq!(
        query_string_value(key.raw(), None).expect("read default"),
        None
    );
    assert_eq!(
        query_string_value(key.raw(), Some(&HSTRING::from("handler"))).expect("read handler"),
        None
    );

    drop(key);
    delete_tree_at(HKEY_CURRENT_USER, &name).expect("remove test key");
}

#[test]
fn oversized_registry_string_values_are_ignored() {
    let name = HSTRING::from(format!(
        "Software\\OccluViewOversizeTest-{}",
        std::process::id()
    ));
    let key = create_key_at(HKEY_CURRENT_USER, &name).expect("test key");
    let oversized = HSTRING::from_wide(&vec![u16::from(b'a'); MAX_STRING_VALUE_BYTES as usize / 2]);
    set_string(key.raw(), None, &oversized).expect("write oversized value");
    assert_eq!(
        query_string_value(key.raw(), None).expect("query oversized value"),
        None
    );
    drop(key);
    delete_tree_at(HKEY_CURRENT_USER, &name).expect("remove test key");
}
