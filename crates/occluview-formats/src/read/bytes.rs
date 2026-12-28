//! Bounded file-byte reading and opened-handle metadata checks.

use std::io::Read;
use std::path::Path;

use occluview_core::Mesh;

use super::MAX_IMPORT_BYTES;
use crate::dispatch::dispatch_by_extension;
use crate::error::FormatError;

/// File bytes read once; a later replacement on disk does not change them.
pub struct FileBytes {
    extension: String,
    bytes: Vec<u8>,
}

/// Bytes plus the handle they came from, for a metadata re-check after hashing.
pub struct OpenedFileBytes {
    file: std::fs::File,
    initial_metadata: std::fs::Metadata,
    bytes: FileBytes,
}

impl OpenedFileBytes {
    /// Bytes read from this handle.
    #[must_use]
    pub fn file_bytes(&self) -> &FileBytes {
        &self.bytes
    }

    /// Metadata captured when the handle was opened.
    #[must_use]
    pub fn initial_metadata(&self) -> &std::fs::Metadata {
        &self.initial_metadata
    }

    /// Re-query the opened handle.
    ///
    /// # Errors
    /// [`FormatError::Io`] when the handle's metadata cannot be read.
    pub fn current_metadata(&self) -> Result<std::fs::Metadata, FormatError> {
        self.file.metadata().map_err(FormatError::Io)
    }
}

impl FileBytes {
    /// Lowercased extension the file was read under.
    #[must_use]
    pub fn extension(&self) -> &str {
        &self.extension
    }

    /// Raw bytes of the file.
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    /// Decode the bytes, preferring magic bytes over the stored extension.
    ///
    /// # Errors
    /// No matching format, memory estimate over budget, or reader rejection.
    pub fn dispatch(&self) -> Result<Mesh, FormatError> {
        dispatch_by_extension(self.extension(), self.as_slice())
    }
}

fn normalized_extension(path: &Path) -> Result<String, FormatError> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or(FormatError::Unsupported)
}

/// Read a file into owned bytes, capped at [`MAX_IMPORT_BYTES`].
///
/// # Errors
/// [`FormatError::Unsupported`], [`FormatError::TooLarge`] or [`FormatError::Io`] on read,
/// including a path that is not a regular file.
pub fn read_file_bytes(path: &Path) -> Result<FileBytes, FormatError> {
    read_file_bytes_with_limit(path, MAX_IMPORT_BYTES)
}

/// As [`read_file_bytes`], with a caller-chosen limit on opened length and bytes read.
///
/// # Errors
/// [`FormatError::Unsupported`], [`FormatError::TooLarge`] over `limit`, or [`FormatError::Io`].
pub fn read_file_bytes_with_limit(path: &Path, limit: u64) -> Result<FileBytes, FormatError> {
    read_opened_file_bytes_with_limit(path, limit).map(|opened| opened.bytes)
}

/// Open a file once into a bounded buffer; a length or mtime change during the read fails.
///
/// # Errors
/// [`FormatError::Unsupported`], [`FormatError::TooLarge`] over `limit`, or [`FormatError::Io`].
pub fn read_opened_file_bytes_with_limit(
    path: &Path,
    limit: u64,
) -> Result<OpenedFileBytes, FormatError> {
    let extension = normalized_extension(path)?;
    let (file, initial_metadata, bytes) = open_bounded_file(path, limit)?;
    Ok(OpenedFileBytes {
        file,
        initial_metadata,
        bytes: FileBytes { extension, bytes },
    })
}

/// Read a file into a bounded buffer without requiring its name to carry a UTF-8 extension.
///
/// # Errors
/// [`FormatError::TooLarge`] over `limit` or [`FormatError::Io`].
pub(crate) fn read_file_bytes_any_extension(
    path: &Path,
    limit: u64,
) -> Result<Vec<u8>, FormatError> {
    open_bounded_file(path, limit).map(|(_, _, bytes)| bytes)
}

/// Read a state file into bytes, refusing any path that is not a regular file.
///
/// # Errors
/// [`std::io::Error`] when the path is missing, is not a regular file, or read fails.
pub fn read_regular_file(path: &Path) -> std::io::Result<Vec<u8>> {
    read_file_bytes_any_extension(path, MAX_IMPORT_BYTES).map_err(|error| match error {
        FormatError::Io(error) => error,
        other => std::io::Error::other(other),
    })
}

fn open_bounded_file(
    path: &Path,
    limit: u64,
) -> Result<(std::fs::File, std::fs::Metadata, Vec<u8>), FormatError> {
    if !std::fs::metadata(path).map_err(FormatError::Io)?.is_file() {
        return Err(FormatError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path is not a regular file",
        )));
    }
    let mut file = std::fs::File::open(path).map_err(FormatError::Io)?;
    let metadata = file.metadata().map_err(FormatError::Io)?;
    if metadata.len() > limit {
        return Err(FormatError::TooLarge {
            bytes: metadata.len(),
            limit,
        });
    }
    let bytes = read_bounded_file_bytes(&mut file, metadata.len(), limit)?;
    let after_read = file.metadata().map_err(FormatError::Io)?;
    if !file_metadata_unchanged(&metadata, &after_read) {
        return Err(FormatError::Io(std::io::Error::new(
            std::io::ErrorKind::Interrupted,
            "file changed during bounded read",
        )));
    }
    Ok((file, metadata, bytes))
}

fn read_bounded_file_bytes(
    reader: &mut impl Read,
    expected_length: u64,
    limit: u64,
) -> Result<Vec<u8>, FormatError> {
    if expected_length > limit {
        return Err(FormatError::TooLarge {
            bytes: expected_length,
            limit,
        });
    }
    let capacity = usize::try_from(expected_length).unwrap_or(0);
    let mut bytes = Vec::new();
    if bytes.try_reserve_exact(capacity).is_err() {
        return Err(FormatError::Io(std::io::Error::other(
            "file length exceeds available memory",
        )));
    }
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(FormatError::Io)?;
    let actual_length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if actual_length > limit {
        return Err(FormatError::TooLarge {
            bytes: actual_length,
            limit,
        });
    }
    if actual_length < expected_length {
        return Err(FormatError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "file ended before its opened length was read",
        )));
    }
    if actual_length > expected_length {
        return Err(FormatError::Io(std::io::Error::new(
            std::io::ErrorKind::Interrupted,
            "file grew during bounded read",
        )));
    }
    Ok(bytes)
}

fn file_metadata_unchanged(before: &std::fs::Metadata, after: &std::fs::Metadata) -> bool {
    before.len() == after.len() && before.modified().ok() == after.modified().ok()
}

#[cfg(test)]
mod tests;
