use super::*;
use windows::Win32::Foundation::{SetLastError, ERROR_ACCESS_DENIED, ERROR_INVALID_HANDLE};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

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
    let name = HSTRING::from(format!("Software\\OccluViewValueTest-{}", std::process::id()));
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
