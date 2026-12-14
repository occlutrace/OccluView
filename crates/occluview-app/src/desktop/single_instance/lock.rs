use std::fs::File;

use anyhow::{Context, Result};

/// Keep `lock_file`, holding its advisory file lock, when this open handle
/// acquires it; `None` means another handle or process holds it.
pub(super) fn classify_lock(lock_file: File) -> Result<Option<File>> {
    match lock_file.try_lock() {
        Ok(()) => Ok(Some(lock_file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => {
            Err(error).context("acquiring single-instance file lock")
        }
    }
}
