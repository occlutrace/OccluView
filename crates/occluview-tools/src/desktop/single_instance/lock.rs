//! Single-instance file locking helpers for acquiring and opening the lock path.

use std::fs::File;
use std::path::Path;

use super::{Context as _, Result};

/// Lock `lock_file`; `None` when another handle or process holds it.
pub(super) fn try_lock_file(lock_file: File) -> Result<Option<File>> {
    match lock_file.try_lock() {
        Ok(()) => Ok(Some(lock_file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => {
            Err(error).context("acquiring single-instance file lock")
        }
    }
}

/// Create the lock file's parent directory when it has one.
pub(super) fn ensure_lock_directory(lock_path: &Path) -> std::io::Result<()> {
    if let Some(parent) = lock_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

/// Open the lock file for read and write without truncating existing contents.
pub(super) fn open_lock_file(lock_path: &Path) -> std::io::Result<File> {
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)
}
