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
