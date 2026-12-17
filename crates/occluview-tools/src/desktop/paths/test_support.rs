//! Test-build state-directory resolver and isolated workspace-test overrides.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(test)]
#[path = "platform.rs"]
mod platform;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

/// Redirect the application state directory in tests.
pub const TEST_STATE_DIR_ENV: &str = "OCCLUVIEW_TEST_STATE_DIR";

static STATE_DIR_OVERRIDE: RwLock<Option<PathBuf>> = RwLock::new(None);

static STATE_DIR_DISABLED: AtomicBool = AtomicBool::new(false);

/// Root for persisted viewer state and single-instance files in test builds.
pub fn app_state_dir() -> Option<PathBuf> {
    test_state_dir(std::env::var_os(TEST_STATE_DIR_ENV))
}

fn test_state_dir(env_dir: Option<OsString>) -> Option<PathBuf> {
    let override_dir = STATE_DIR_OVERRIDE.read().ok().and_then(|path| path.clone());
    resolve_test_state_dir(
        STATE_DIR_DISABLED.load(Ordering::Acquire),
        override_dir,
        env_dir,
    )
}

pub(super) fn resolve_test_state_dir(
    disabled: bool,
    override_dir: Option<PathBuf>,
    env_dir: Option<OsString>,
) -> Option<PathBuf> {
    if disabled {
        return None;
    }
    override_dir.or_else(|| env_dir.map(PathBuf::from))
}

/// Disable the platform state directory for tests that must not persist state.
pub fn disable() {
    STATE_DIR_DISABLED.store(true, Ordering::Release);
}

/// Restores the previous state-directory override when dropped.
pub struct StateDirGuard {
    previous: Option<PathBuf>,
    previous_disabled: bool,
}

impl StateDirGuard {
    /// Redirect app state into `path` until the guard drops.
    pub fn set(path: &Path) -> Self {
        let previous_disabled = STATE_DIR_DISABLED.swap(false, Ordering::AcqRel);
        let previous = STATE_DIR_OVERRIDE
            .write()
            .map_or(None, |mut slot| slot.replace(path.to_path_buf()));
        Self {
            previous,
            previous_disabled,
        }
    }
}

impl Drop for StateDirGuard {
    fn drop(&mut self) {
        if let Ok(mut slot) = STATE_DIR_OVERRIDE.write() {
            *slot = self.previous.take();
        }
        STATE_DIR_DISABLED.store(self.previous_disabled, Ordering::Release);
    }
}
