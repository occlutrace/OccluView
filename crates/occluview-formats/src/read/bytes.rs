use super::MAX_IMPORT_BYTES;
use crate::dispatch::dispatch_by_extension;
use crate::error::FormatError;
use occluview_core::Mesh;
use std::io::Read;
use std::path::Path;

/// Owned file bytes. Parsing must not depend on a file that another process
/// may replace or truncate while the import is in progress.
pub struct FileBytes {
    extension: String,
    bytes: Vec<u8>,
}

/// Owned primary bytes and the open handle they were read from.
///
/// The handle allows a metadata re-check after hashing; companion files stay
/// path based and are resolved by the canonical dispatcher.
pub struct OpenedFileBytes {
    file: std::fs::File,
    initial_metadata: std::fs::Metadata,
    bytes: FileBytes,
}

impl OpenedFileBytes {
    /// Borrow the owned bytes read from the opened file.
    #[must_use]
    pub fn file_bytes(&self) -> &FileBytes {
        &self.bytes
    }

    /// Metadata observed on the same handle before its bounded read.
    #[must_use]
    pub fn initial_metadata(&self) -> &std::fs::Metadata {
        &self.initial_metadata
    }

    /// Query the same opened file handle again.
    ///
    /// # Errors
    /// Returns [`FormatError::Io`] if the handle cannot be queried.
    pub fn current_metadata(&self) -> Result<std::fs::Metadata, FormatError> {
        self.file.metadata().map_err(FormatError::Io)
    }
}

impl FileBytes {
    /// Return the normalized lowercase extension used for dispatch.
    #[must_use]
    pub fn extension(&self) -> &str {
        &self.extension
    }

    /// Borrow the file contents as a byte slice.
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    /// Dispatch the loaded bytes through the canonical format readers.
    ///
    /// # Errors
    /// See [`dispatch_by_extension`].
    pub fn dispatch(&self) -> Result<Mesh, FormatError> {
        dispatch_by_extension(self.extension(), self.as_slice())
    }
}

fn normalized_extension(path: &Path) -> Result<String, FormatError> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or(FormatError::Unsupported {
            extension: String::new(),
        })
}

/// Read a file into owned bytes, refusing anything above [`MAX_IMPORT_BYTES`].
///
/// A concurrent short read reports `UnexpectedEof`; a later truncation cannot
/// invalidate this buffer.
///
/// # Errors
/// - [`FormatError::Io`] if the file cannot be opened or read.
/// - [`FormatError::TooLarge`] if the file exceeds the limit.
/// - [`FormatError::Unsupported`] when the file has no UTF-8 extension.
pub fn read_file_bytes(path: &Path) -> Result<FileBytes, FormatError> {
    read_file_bytes_with_limit(path, MAX_IMPORT_BYTES)
}

/// As [`read_file_bytes`], with a caller-chosen limit.
///
/// The opened length and the bytes actually read are both checked against the
/// limit; the owned byte count must also match the opened length.
///
/// # Errors
/// See [`read_file_bytes`].
pub fn read_file_bytes_with_limit(path: &Path, limit: u64) -> Result<FileBytes, FormatError> {
    read_opened_file_bytes_with_limit(path, limit).map(|opened| opened.bytes)
}

/// Open a file once and read its primary bytes into an owned, bounded buffer.
///
/// The returned handle supports a later metadata check after content hashing.
/// The byte count must exactly match the length observed on that handle before
/// the read; a short read reports `UnexpectedEof`, and a changed length or mtime
/// reports an I/O interruption. Reads are capped at `limit + 1` bytes.
///
/// # Errors
/// - [`FormatError::Io`] if opening, reading, or metadata access fails.
/// - [`FormatError::TooLarge`] if the opened file or bytes read exceed `limit`.
/// - [`FormatError::Unsupported`] when the file has no UTF-8 extension.
pub fn read_opened_file_bytes_with_limit(
    path: &Path,
    limit: u64,
) -> Result<OpenedFileBytes, FormatError> {
    let extension = normalized_extension(path)?;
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
    Ok(OpenedFileBytes {
        file,
        initial_metadata: metadata,
        bytes: FileBytes { extension, bytes },
    })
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
    let mut bytes = Vec::with_capacity(capacity);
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
mod tests {
    use super::{FormatError, read_bounded_file_bytes};
    use std::io::{Cursor, ErrorKind};

    #[test]
    fn a_short_read_is_an_unexpected_eof() {
        let mut reader = Cursor::new(b"ab".to_vec());
        let error = read_bounded_file_bytes(&mut reader, 3, 8).expect_err("short source");
        assert!(
            matches!(error, FormatError::Io(error) if error.kind() == ErrorKind::UnexpectedEof)
        );
    }

    #[test]
    fn reading_past_the_cap_returns_too_large_at_the_extra_byte() {
        let mut reader = Cursor::new(b"123456".to_vec());
        let error = read_bounded_file_bytes(&mut reader, 5, 5).expect_err("over-cap source");
        assert!(matches!(
            error,
            FormatError::TooLarge { bytes: 6, limit: 5 }
        ));
    }
}
