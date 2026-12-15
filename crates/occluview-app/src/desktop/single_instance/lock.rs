use std::fs::File;

use anyhow::{Context, Result};

/// Lock `lock_file`; `None` when another handle or process holds it.
pub(super) fn classify_lock(lock_file: File) -> Result<Option<File>> {
    match lock_file.try_lock() {
        Ok(()) => Ok(Some(lock_file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => {
            Err(error).context("acquiring single-instance file lock")
        }
    }
}
