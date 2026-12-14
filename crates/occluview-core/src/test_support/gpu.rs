use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// Report a GPU-test skip on stderr, or fail when the test lane requires GPU
/// coverage.
///
/// `OCCLUVIEW_REQUIRE_GPU_TESTS` set to any value other than `0` makes a skip a
/// failure; unset or `0` allows it.
// A skipped GPU test must report on stderr; a required GPU is a test failure.
#[allow(clippy::panic, clippy::print_stderr)]
pub fn report_gpu_test_skip(test_name: &str, reason: &str) {
    let reason = reason.replace(['\n', '\r'], " ");
    let may_skip = std::env::var_os("OCCLUVIEW_REQUIRE_GPU_TESTS").is_none_or(|value| value == "0");
    assert!(
        may_skip,
        "OCCLUVIEW_REQUIRE_GPU_TESTS is set, but {test_name} cannot run: {reason}"
    );
    eprintln!("SKIPPED ({reason}): {test_name}");
}

/// Serialize renderer tests behind one process-wide lock.
///
/// On Unix the first call creates a private `0700` directory under the system
/// temp directory, named from `runtime_name`, and points `XDG_RUNTIME_DIR` at
/// it when that variable is unset; later calls create nothing. On Unix every
/// call refuses a symlink at the `runtime_name` path. `runtime_name` must be a
/// single path component and is ignored on other platforms.
pub fn acquire_render_test_guard(runtime_name: &str) -> MutexGuard<'static, ()> {
    static RENDER_TEST_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    ensure_test_runtime_dir(runtime_name);
    RENDER_TEST_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

#[cfg(unix)]
// Test setup failures are the intended outcome.
#[allow(clippy::panic)]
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

    use super::ensure_test_runtime_dir;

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
}
