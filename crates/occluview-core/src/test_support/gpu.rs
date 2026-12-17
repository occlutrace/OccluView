//! Render-test serialization and GPU skip helpers.

#![allow(
    unsafe_code,
    reason = "edition 2024 environment mutation runs inside the serialized render-test setup"
)]

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

static RENDER_TEST_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

/// Reports a GPU-test skip on stderr; fails if `OCCLUVIEW_REQUIRE_GPU_TESTS` is set and not `0`.
#[expect(
    clippy::print_stderr,
    reason = "skipped tests print to stderr and required tests fail through the assert"
)]
pub fn report_gpu_test_skip(test_name: &str, reason: &str) {
    let reason = reason.replace(['\n', '\r'], " ");
    let may_skip = std::env::var_os("OCCLUVIEW_REQUIRE_GPU_TESTS").is_none_or(|value| value == "0");
    assert!(
        may_skip,
        "OCCLUVIEW_REQUIRE_GPU_TESTS is set, but {test_name} cannot run: {reason}"
    );
    eprintln!("SKIPPED ({reason}): {test_name}");
}

/// Serializes renderer tests and installs `XDG_RUNTIME_DIR` on Unix.
/// `runtime_name` must be one non-empty non-dot path component; only the first name is used, and
/// a symlinked dir panics.
pub fn acquire_render_test_guard(runtime_name: &str) -> MutexGuard<'static, ()> {
    assert!(
        !runtime_name.is_empty()
            && !runtime_name.contains(['/', '\\'])
            && runtime_name != "."
            && runtime_name != "..",
        "runtime_name must be one path component"
    );
    let guard = RENDER_TEST_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    ensure_test_runtime_dir(runtime_name);
    guard
}

#[cfg(unix)]
fn ensure_test_runtime_dir(runtime_name: &str) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::path::PathBuf;

    static RUNTIME_DIR: OnceLock<PathBuf> = OnceLock::new();

    let dir = std::env::temp_dir().join(format!("occluview-{runtime_name}-wgpu-runtime"));
    if let Ok(metadata) = std::fs::symlink_metadata(&dir) {
        assert!(
            !metadata.file_type().is_symlink(),
            "{} is a symlink; refusing to use it as the test runtime dir",
            dir.display()
        );
    }

    let runtime_dir = RUNTIME_DIR.get_or_init(|| {
        let create = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir);
        assert!(
            create.is_ok(),
            "create {runtime_name} test runtime dir: {create:?}"
        );

        let permissions = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        assert!(
            permissions.is_ok(),
            "set {runtime_name} test runtime dir permissions: {permissions:?}"
        );
        dir.clone()
    });

    if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
        // SAFETY: every render test acquires RENDER_TEST_LOCK before reaching this
        // mutation, and no other code reads or writes XDG_RUNTIME_DIR.
        unsafe { std::env::set_var("XDG_RUNTIME_DIR", runtime_dir) };
    }
}

#[cfg(not(unix))]
fn ensure_test_runtime_dir(_: &str) {}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;

    use super::{RENDER_TEST_LOCK, acquire_render_test_guard, ensure_test_runtime_dir};

    #[test]
    fn a_symlinked_test_runtime_dir_is_refused_without_touching_the_target() {
        let unique = format!(
            "symlink-regression-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock after the Unix epoch")
                .as_nanos()
        );
        let base = std::env::temp_dir();
        let victim = base.join(format!("occluview-{unique}-victim"));
        std::fs::create_dir_all(&victim).expect("create victim dir");
        std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o750))
            .expect("set victim permissions");
        let runtime_dir = base.join(format!("occluview-{unique}-wgpu-runtime"));
        symlink(&victim, &runtime_dir).expect("symlink runtime dir");

        let result = std::panic::catch_unwind(|| ensure_test_runtime_dir(&unique));

        let mode = std::fs::metadata(&victim)
            .expect("read victim metadata")
            .permissions()
            .mode()
            & 0o777;
        std::fs::remove_file(&runtime_dir).expect("remove symlink");
        std::fs::remove_dir_all(&victim).expect("remove victim dir");

        assert!(result.is_err(), "a symlinked runtime dir must be refused");
        assert_eq!(
            mode, 0o750,
            "the symlink target permissions must not change"
        );
    }

    #[test]
    fn runtime_name_with_a_path_separator_is_rejected() {
        let unique = format!(
            "escape-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock after the Unix epoch")
                .as_nanos()
        );
        let runtime_name = format!("nested/{unique}");
        let escaped = std::env::temp_dir()
            .join("occluview-nested")
            .join(format!("{unique}-wgpu-runtime"));
        let result = std::panic::catch_unwind(|| acquire_render_test_guard(&runtime_name));

        assert!(
            result.is_err(),
            "a separator in runtime_name must be rejected"
        );
        assert!(
            !escaped.exists(),
            "no runtime directory may be created for a runtime name with a separator"
        );
    }

    #[test]
    fn empty_dot_and_dotdot_runtime_names_are_rejected() {
        for invalid in ["", ".", ".."] {
            let result = std::panic::catch_unwind(|| acquire_render_test_guard(invalid));
            assert!(
                result.is_err(),
                "invalid runtime_name {invalid:?} must be rejected"
            );
        }
    }

    #[test]
    fn render_guard_installs_runtime_dir_under_the_lock() {
        let existing = std::env::var_os("XDG_RUNTIME_DIR");
        let guard = acquire_render_test_guard("lock_order");
        let expected_dir = std::env::temp_dir().join("occluview-lock_order-wgpu-runtime");
        let metadata = std::fs::metadata(&expected_dir).expect("test runtime directory exists");
        assert!(metadata.is_dir(), "test runtime path is a directory");
        assert_eq!(
            metadata.permissions().mode() & 0o777,
            0o700,
            "test runtime directory is private"
        );
        let installed = installed_runtime_dir();
        if let Some(existing) = existing {
            assert_eq!(installed.as_os_str(), existing.as_os_str());
        } else {
            assert_eq!(installed, expected_dir);
        }
        let lock = RENDER_TEST_LOCK
            .get()
            .expect("render test lock initialized");
        assert!(
            lock.try_lock().is_err(),
            "the guard holds the render test lock"
        );
        drop(guard);
        let second = acquire_render_test_guard("lock_order");
        assert_eq!(installed_runtime_dir(), installed);
        drop(second);
    }

    fn installed_runtime_dir() -> PathBuf {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").expect("the guard sets XDG_RUNTIME_DIR");
        let metadata = std::fs::metadata(&dir).expect("the installed directory exists");
        assert!(metadata.is_dir(), "XDG_RUNTIME_DIR points at a directory");
        let mode = metadata.permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "the installed directory is private");
        PathBuf::from(dir)
    }
}
