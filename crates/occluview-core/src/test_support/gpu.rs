use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// Report a GPU-test skip on stderr as `SKIPPED (<reason>): <test_name>`, replacing line breaks in
/// `reason` with spaces. Fails instead when `OCCLUVIEW_REQUIRE_GPU_TESTS` is set to any value
/// other than `0`; an unset variable allows the skip.
// A skipped GPU test reports on stderr; a required test fails through the assert.
#[expect(clippy::print_stderr)]
pub fn report_gpu_test_skip(test_name: &str, reason: &str) {
    let reason = reason.replace(['\n', '\r'], " ");
    let may_skip = std::env::var_os("OCCLUVIEW_REQUIRE_GPU_TESTS").is_none_or(|value| value == "0");
    assert!(
        may_skip,
        "OCCLUVIEW_REQUIRE_GPU_TESTS is set, but {test_name} cannot run: {reason}"
    );
    eprintln!("SKIPPED ({reason}): {test_name}");
}

/// Serialize renderer tests behind one process-wide lock. On Unix, the first call per process
/// ensures the private (0700) runtime directory named from its `runtime_name` exists, reusing an
/// existing directory, and records it; later calls reuse that recorded directory regardless of
/// their `runtime_name`, and each call sets `XDG_RUNTIME_DIR` when it is unset. Other platforms
/// validate the name and only take the lock. A poisoned lock is recovered. `runtime_name` must be
/// one non-empty path component without path separators and not `.` or `..`; a symlinked runtime
/// directory is refused.
pub fn acquire_render_test_guard(runtime_name: &str) -> MutexGuard<'static, ()> {
    assert!(
        !runtime_name.is_empty()
            && !runtime_name.contains(['/', '\\'])
            && runtime_name != "."
            && runtime_name != "..",
        "runtime_name must be one path component"
    );
    static RENDER_TEST_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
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
            "{dir:?} is a symlink; refusing to use it as the test runtime dir"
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
        std::env::set_var("XDG_RUNTIME_DIR", runtime_dir);
    }
}

#[cfg(not(unix))]
fn ensure_test_runtime_dir(_: &str) {}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;

    use super::{acquire_render_test_guard, ensure_test_runtime_dir};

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
        assert_eq!(mode, 0o750, "the symlink target permissions must not change");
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

        assert!(result.is_err(), "a separator in runtime_name must be rejected");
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
        use std::sync::mpsc;
        use std::thread;
        use std::time::Duration;

        std::env::remove_var("XDG_RUNTIME_DIR");

        let (first_holds, first_held) = mpsc::channel::<PathBuf>();
        let (release_first, first_released) = mpsc::channel();
        let first = thread::spawn(move || {
            let guard = acquire_render_test_guard("lock_order");
            let dir = installed_runtime_dir();
            first_holds.send(dir).expect("signal the held guard");
            first_released.recv().expect("wait for release");
            drop(guard);
        });
        let expected_dir = first_held.recv().expect("first guard");

        std::env::remove_var("XDG_RUNTIME_DIR");
        let (second_attempts, second_attempted) = mpsc::channel();
        let (second_holds, second_held) = mpsc::channel();
        let second = thread::spawn(move || {
            second_attempts.send(()).expect("signal the attempt");
            let _guard = acquire_render_test_guard("lock_order");
            assert_eq!(installed_runtime_dir(), expected_dir);
            second_holds.send(()).expect("signal the second guard");
        });
        second_attempted.recv().expect("second attempt");
        thread::sleep(Duration::from_millis(200));
        assert!(
            std::env::var_os("XDG_RUNTIME_DIR").is_none(),
            "the runtime dir must not be installed while another guard is held"
        );
        assert!(
            second_held.recv_timeout(Duration::ZERO).is_err(),
            "the second guard must wait while the first is held"
        );

        release_first.send(()).expect("release the first guard");
        second_held
            .recv_timeout(Duration::from_secs(5))
            .expect("second guard after the first is dropped");
        first.join().expect("first thread");
        second.join().expect("second thread");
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
