//! macOS single-instance ownership: an advisory file lock in the app state directory.

use std::path::PathBuf;

use super::{Context as _, Result, SingleInstance};

const LOCK_FILE_NAME: &str = "single-instance.lock";

pub(super) fn acquire() -> Result<SingleInstance> {
    let lock_path = lock_file_path().context("locating single-instance lock file")?;
    acquire_lock_file(lock_path)
}

fn lock_file_path() -> Option<PathBuf> {
    crate::desktop::paths::app_state_dir().map(|base| base.join(LOCK_FILE_NAME))
}

fn acquire_lock_file(lock_path: PathBuf) -> Result<SingleInstance> {
    super::lock::ensure_lock_directory(&lock_path).context("creating single-instance directory")?;

    let lock_file = super::lock::open_lock_file(&lock_path)
        .with_context(|| format!("opening single-instance lock {}", lock_path.display()))?;

    let Some(lock_file) = super::lock::try_lock_file(lock_file)? else {
        return Ok(SingleInstance {
            lock_file: None,
            secondary: true,
        });
    };
    Ok(SingleInstance {
        lock_file: Some(lock_file),
        secondary: false,
    })
}

#[cfg(test)]
mod tests;
