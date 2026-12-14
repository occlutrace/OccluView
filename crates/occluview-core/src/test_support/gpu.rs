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

/// Serialise renderer tests behind one process-wide lock. On Unix the first
/// call also creates a private `XDG_RUNTIME_DIR` when it is unset.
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
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    static RUNTIME_DIR: OnceLock<PathBuf> = OnceLock::new();
    let runtime_dir = RUNTIME_DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("occluview-{runtime_name}-wgpu-runtime"));
        let create = std::fs::create_dir_all(&dir);
        assert!(
            create.is_ok(),
            "create {runtime_name} test runtime dir: {create:?}"
        );

        let permissions = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        assert!(
            permissions.is_ok(),
            "set {runtime_name} test runtime dir permissions: {permissions:?}"
        );
        dir
    });

    if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
        std::env::set_var("XDG_RUNTIME_DIR", runtime_dir);
    }
}

#[cfg(not(unix))]
fn ensure_test_runtime_dir(_: &str) {}
