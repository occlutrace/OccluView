//! File metadata snapshots used for thumbnail cache keys and source change detection.
//! Stat failures become format I/O errors; missing mtimes stay zero and failed rechecks unchanged.

use std::io::Read;
use std::path::Path;
use std::time::UNIX_EPOCH;

use occluview_formats::FormatError;
use sha2::{Digest, Sha256};

use crate::ThumbnailError;

const FINGERPRINT_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::render_thumb) struct ThumbnailFileMetadata {
    pub(in crate::render_thumb) byte_len: u64,
    /// Nanoseconds since the Unix epoch; 0 when unavailable or before the epoch.
    pub(in crate::render_thumb) modified_nanos: u128,
}

pub(in crate::render_thumb) fn thumbnail_file_metadata(
    path: &Path,
) -> Result<ThumbnailFileMetadata, ThumbnailError> {
    thumbnail_file_metadata_and_regular(path).map(|(metadata, _)| metadata)
}

pub(in crate::render_thumb) fn thumbnail_file_metadata_and_regular(
    path: &Path,
) -> Result<(ThumbnailFileMetadata, bool), ThumbnailError> {
    let metadata = std::fs::metadata(path).map_err(format_io_error)?;
    let is_regular_file = metadata.is_file();
    Ok((thumbnail_file_metadata_from_std(&metadata), is_regular_file))
}

pub(in crate::render_thumb) fn thumbnail_file_metadata_from_std(
    metadata: &std::fs::Metadata,
) -> ThumbnailFileMetadata {
    let modified_nanos = metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    ThumbnailFileMetadata {
        byte_len: metadata.len(),
        modified_nanos,
    }
}

/// Length and SHA-256 of the whole file. The path cache answers before the file is decoded, so
/// its key has to notice a same-size, same-mtime change anywhere in it.
pub(in crate::render_thumb) fn thumbnail_file_fingerprint(
    path: &Path,
    byte_len: u64,
) -> Result<[u8; 32], ThumbnailError> {
    let file = std::fs::File::open(path).map_err(format_io_error)?;
    let mut reader = file.take(byte_len);
    let mut hasher = Sha256::new();
    hasher.update(byte_len.to_le_bytes());
    let mut chunk = vec![0_u8; FINGERPRINT_CHUNK_BYTES];
    let mut total = 0_u64;
    loop {
        let count = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format_io_error(error)),
        };
        hasher.update(&chunk[..count]);
        total = total.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
    }
    if total != byte_len {
        return Err(format_io_error(std::io::ErrorKind::UnexpectedEof.into()));
    }
    Ok(hasher.finalize().into())
}

/// Whether the size or mtime differs from `measured`; a stat error counts as unchanged.
pub(in crate::render_thumb) fn thumbnail_file_changed_since(
    path: &Path,
    measured: &ThumbnailFileMetadata,
) -> bool {
    thumbnail_file_metadata(path).is_ok_and(|now| {
        now.byte_len != measured.byte_len || now.modified_nanos != measured.modified_nanos
    })
}

fn format_io_error(error: std::io::Error) -> ThumbnailError {
    ThumbnailError::Format(FormatError::Io(error))
}
