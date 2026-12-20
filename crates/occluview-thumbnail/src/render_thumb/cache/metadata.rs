//! File metadata snapshots used for thumbnail cache keys and source change detection.
//! Stat failures become format I/O errors; missing mtimes stay zero and failed rechecks unchanged.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

use occluview_formats::FormatError;
use sha2::{Digest, Sha256};

use crate::ThumbnailError;

const FINGERPRINT_WINDOW_BYTES: u64 = 64 * 1024;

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

/// Length and SHA-256 of the first and last 64 KiB; catches same-size, same-mtime rewrites.
pub(in crate::render_thumb) fn thumbnail_file_fingerprint(
    path: &Path,
    byte_len: u64,
) -> Result<[u8; 32], ThumbnailError> {
    let mut file = std::fs::File::open(path).map_err(format_io_error)?;
    let head_len = byte_len.min(FINGERPRINT_WINDOW_BYTES);
    let tail_start = byte_len
        .saturating_sub(FINGERPRINT_WINDOW_BYTES)
        .max(head_len);
    let mut hasher = Sha256::new();
    hasher.update(byte_len.to_le_bytes());
    hash_file_range(&mut file, 0, head_len, &mut hasher).map_err(format_io_error)?;
    hash_file_range(&mut file, tail_start, byte_len - tail_start, &mut hasher)
        .map_err(format_io_error)?;
    Ok(hasher.finalize().into())
}

fn hash_file_range(
    file: &mut std::fs::File,
    start: u64,
    len: u64,
    hasher: &mut Sha256,
) -> std::io::Result<()> {
    file.seek(SeekFrom::Start(start))?;
    let mut window = Vec::new();
    file.by_ref().take(len).read_to_end(&mut window)?;
    if u64::try_from(window.len()).unwrap_or(u64::MAX) != len {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    hasher.update(&window);
    Ok(())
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
