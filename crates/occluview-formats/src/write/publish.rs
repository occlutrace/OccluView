use crate::error::FormatError;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Resolve a symlink chain to its overwrite target. A missing path is returned unchanged
/// so the caller can create it.
///
/// # Errors
///
/// Returns the inspection error when the destination cannot be inspected for a reason
/// other than absence, [`std::io::ErrorKind::InvalidInput`] when the chain contains more
/// than eight links, or the I/O error from reading a link.
pub fn resolve_overwrite_destination(path: &Path) -> std::io::Result<PathBuf> {
    const MAX_DESTINATION_LINKS: usize = 8;
    let mut current = path.to_path_buf();
    for depth in 0..=MAX_DESTINATION_LINKS {
        let metadata = match std::fs::symlink_metadata(&current) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(current),
            Err(error) => return Err(error),
        };
        if !metadata.file_type().is_symlink() {
            return Ok(current);
        }
        if depth == MAX_DESTINATION_LINKS {
            break;
        }
        let target = std::fs::read_link(&current)?;
        current = if target.is_absolute() {
            target
        } else {
            match current.parent() {
                Some(parent) => parent.join(target),
                None => return Ok(current),
            }
        };
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        format!(
            "destination is a symbolic-link chain that does not resolve to a file after {MAX_DESTINATION_LINKS} steps"
        ),
    ))
}

static NEXT_EXPORT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// Create a sibling temporary for `destination`. On Unix it takes `mode` at
/// creation so staged data is never more accessible than the file it replaces.
pub(super) fn create_export_temp(
    path: &Path,
    mode: Option<std::fs::Permissions>,
) -> Result<(PathBuf, File), FormatError> {
    #[cfg(unix)]
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    #[cfg(not(unix))]
    let _ = mode;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new("mesh"));
    for _ in 0..16 {
        let id = NEXT_EXPORT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let mut temporary_name = OsString::from(".");
        temporary_name.push(file_name);
        temporary_name.push(format!(".occluview-{id}.tmp"));
        let temporary = parent.join(temporary_name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if let Some(requested) = mode.as_ref() {
            options.mode(requested.mode());
        }
        match options.open(&temporary) {
            Ok(file) => {
                #[cfg(unix)]
                if let Some(requested) = mode {
                    if let Err(error) = file.set_permissions(requested) {
                        drop(file);
                        let _ = std::fs::remove_file(&temporary);
                        return Err(error.into());
                    }
                }
                return Ok((temporary, file));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not reserve a temporary export path",
    )
    .into())
}

#[cfg(not(windows))]
pub(super) fn publish_new_export_file(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    match std::fs::hard_link(temporary, destination) {
        Ok(()) => {
            // A cleanup failure must not fail the published export.
            let _ = std::fs::remove_file(temporary);
            Ok(())
        }
        Err(error) if !should_publish_by_copy(&error) => Err(error),
        // The filesystem will not link here: keep create-new semantics with an exclusive copy.
        Err(_) => publish_by_exclusive_copy(temporary, destination),
    }
}

/// Whether a failed hard link falls back to a copy: every error except an existing
/// destination, which the caller must report as a collision.
#[cfg(not(windows))]
fn should_publish_by_copy(error: &std::io::Error) -> bool {
    error.kind() != std::io::ErrorKind::AlreadyExists
}

/// Publish by copy into a reserved name: create-new holds, atomicity does not.
#[cfg(not(windows))]
fn publish_by_exclusive_copy(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    let mut source = File::open(temporary)?;
    let mut target = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let copied = std::io::copy(&mut source, &mut target).and_then(|_| target.sync_all());
    drop(target);
    match copied {
        Ok(()) => {
            let _ = std::fs::remove_file(temporary);
            Ok(())
        }
        Err(error) => {
            let _ = std::fs::remove_file(destination);
            Err(error)
        }
    }
}

#[cfg(windows)]
pub(super) fn publish_new_export_file(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    move_export_file(temporary, destination, false)
}

#[cfg(not(windows))]
pub(super) fn replace_export_file(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    std::fs::rename(temporary, destination)
}

#[cfg(windows)]
pub(super) fn replace_export_file(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    move_export_file(temporary, destination, true)
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "MoveFileExW gives a write-through replace that std::fs::rename cannot"
)]
fn move_export_file(
    temporary: &Path,
    destination: &Path,
    replace_existing: bool,
) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS};
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let temporary: Vec<u16> = temporary
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut flags = MOVEFILE_WRITE_THROUGH;
    if replace_existing {
        flags |= MOVEFILE_REPLACE_EXISTING;
    }
    // SAFETY: both paths are NUL-terminated wide strings that outlive the call,
    // and `MoveFileExW` only reads them.
    unsafe {
        MoveFileExW(
            PCWSTR(temporary.as_ptr()),
            PCWSTR(destination.as_ptr()),
            flags,
        )
    }
    .map_err(|error| {
        let code = error.code();
        if code == ERROR_ALREADY_EXISTS.to_hresult() || code == ERROR_FILE_EXISTS.to_hresult() {
            std::io::Error::new(std::io::ErrorKind::AlreadyExists, error.to_string())
        } else {
            std::io::Error::other(error.to_string())
        }
    })
}

#[cfg(test)]
mod tests;
