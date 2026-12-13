use super::MAX_IMPORT_BYTES;
use crate::dispatch::dispatch_by_extension;
use crate::error::FormatError;
use occluview_core::Mesh;
use std::io::Read;
use std::path::Path;

/// Owned file bytes, unaffected by another process replacing the file mid-import.
pub struct FileBytes {
    extension: String,
    bytes: Vec<u8>,
}

/// Owned primary bytes and the handle they were read from, for a metadata
/// re-check after hashing.
pub struct OpenedFileBytes {
    file: std::fs::File,
    initial_metadata: std::fs::Metadata,
    bytes: FileBytes,
}

impl OpenedFileBytes {
    #[must_use]
    pub fn file_bytes(&self) -> &FileBytes {
        &self.bytes
    }

    /// Metadata observed on the same handle before its bounded read.
    #[must_use]
    pub fn initial_metadata(&self) -> &std::fs::Metadata {
        &self.initial_metadata
    }

    /// Query the opened handle again; fails with [`FormatError::Io`] if it cannot
    /// be queried.
    pub fn current_metadata(&self) -> Result<std::fs::Metadata, FormatError> {
        self.file.metadata().map_err(FormatError::Io)
    }
}

impl FileBytes {
    /// Normalized lowercase extension used for dispatch.
    #[must_use]
    pub fn extension(&self) -> &str {
        &self.extension
    }

    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    /// Dispatch the loaded bytes; errors come from [`dispatch_by_extension`].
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

/// Read a file into owned bytes, capped at [`MAX_IMPORT_BYTES`]. A concurrent
/// short read is `UnexpectedEof`; a later truncation cannot invalidate the buffer.
pub fn read_file_bytes(path: &Path) -> Result<FileBytes, FormatError> {
    read_file_bytes_with_limit(path, MAX_IMPORT_BYTES)
}

/// As [`read_file_bytes`], with a caller-chosen limit; the opened length and the
/// bytes read are both checked against it.
pub fn read_file_bytes_with_limit(path: &Path, limit: u64) -> Result<FileBytes, FormatError> {
    read_opened_file_bytes_with_limit(path, limit).map(|opened| opened.bytes)
}

/// Open a file once and read its primary bytes into an owned, bounded buffer.
/// The byte count must match the length seen on the handle, and a changed length
/// or mtime reports an I/O interruption. Reads are capped at `limit + 1`.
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
