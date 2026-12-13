use crate::error::FormatError;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Follow a destination symlink chain to the file an overwrite targets.
///
/// Returns the path unchanged for a missing path or a regular file. A chain
/// still unresolved after 8 links is an error, because the later rename would
/// replace the link inode and leave the target stale.
///
/// # Errors
///
/// [`std::io::ErrorKind::InvalidInput`] when the chain cannot be resolved to a
/// regular path.
pub fn resolve_overwrite_destination(path: &Path) -> std::io::Result<PathBuf> {
    /// Symlink hops followed before the chain is treated as unresolved.
    const MAX_DESTINATION_LINKS: usize = 8;
    let mut current = path.to_path_buf();
    for depth in 0..=MAX_DESTINATION_LINKS {
        // A missing path is not an error: `create_export_temp` and the rename
        // create it, and that is what the caller wants for a new file.
        let Ok(metadata) = std::fs::symlink_metadata(&current) else {
            return Ok(current);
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

pub(super) fn create_export_temp(path: &Path) -> Result<(PathBuf, File), FormatError> {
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
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => return Ok((temporary, file)),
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
    // `hard_link` fails with AlreadyExists instead of replacing a file.
    match std::fs::hard_link(temporary, destination) {
        Ok(()) => {
            // The destination now owns the complete inode; a cleanup failure
            // must not fail a published export.
            let _ = std::fs::remove_file(temporary);
            Ok(())
        }
        Err(error) if !should_publish_by_copy(&error) => Err(error),
        // No `link(2)` (exFAT, vfat, link-disabled mounts): reserve the
        // destination with `create_new` and copy, keeping create-new semantics.
        Err(_) => publish_by_exclusive_copy(temporary, destination),
    }
}

/// True when the link failure was not a destination collision, so the copy
/// fallback must be used.
#[cfg(not(windows))]
pub(super) fn should_publish_by_copy(error: &std::io::Error) -> bool {
    error.kind() != std::io::ErrorKind::AlreadyExists
}

/// Publish the finished temporary into a reserved destination name without
/// links.
///
/// Keeps the create-new contract (no replacement, a collision reports
/// [`std::io::ErrorKind::AlreadyExists`]) but not atomicity: the destination is
/// visible while it is copied, so a crash can leave a partial export.
#[cfg(not(windows))]
pub(super) fn publish_by_exclusive_copy(temporary: &Path, destination: &Path) -> std::io::Result<()> {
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
            // A half-written file must not be mistaken for the export.
            let _ = std::fs::remove_file(destination);
            Err(error)
        }
    }
}

#[cfg(windows)]
pub(super) fn publish_new_export_file(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    // MoveFileEx without REPLACE_EXISTING keeps create-new semantics without
    // hard links on FAT, network, and restricted Windows volumes.
    move_export_file(temporary, destination, false)
}

#[cfg(not(windows))]
pub(super) fn replace_export_file(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    // Both paths are created in the destination directory, so rename is an
    // atomic replacement on the supported Unix filesystems.
    std::fs::rename(temporary, destination)
}

#[cfg(windows)]
pub(super) fn replace_export_file(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    move_export_file(temporary, destination, true)
}

#[cfg(windows)]
#[allow(unsafe_code)]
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
    // Without `MOVEFILE_REPLACE_EXISTING`, an existing destination fails here
    // with ERROR_ALREADY_EXISTS (or ERROR_FILE_EXISTS). Callers detect a
    // create-new collision by `ErrorKind::AlreadyExists`, so a flat
    // `ErrorKind::Other` would make the batch retry treat every collision as a
    // hard failure on Windows. Keep the Win32 text for the operator either way.
    .map_err(|error| {
        let code = error.code();
        if code == ERROR_ALREADY_EXISTS.to_hresult() || code == ERROR_FILE_EXISTS.to_hresult() {
            std::io::Error::new(std::io::ErrorKind::AlreadyExists, error.to_string())
        } else {
            std::io::Error::other(error.to_string())
        }
    })
}
