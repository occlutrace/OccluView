use super::keys::{ThumbnailFileCacheKey, ThumbnailStreamCacheKey};
use super::super::{MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES, ThumbnailError};
use occluview_formats::{FormatError, FormatKind};
use std::path::Path;
use std::time::UNIX_EPOCH;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::render_thumb) struct ThumbnailFileMetadata {
    pub(in crate::render_thumb) byte_len: u64,
    pub(in crate::render_thumb) modified_nanos: u128,
}

#[derive(Debug)]
pub(in crate::render_thumb) struct FileThumbnailRenderPlan {
    pub(in crate::render_thumb) metadata: ThumbnailFileMetadata,
    pub(in crate::render_thumb) cache_key: ThumbnailFileCacheKey,
}

#[derive(Debug)]
pub(in crate::render_thumb) enum FileThumbnailPreflightError {
    UnsupportedExtension,
    Metadata(ThumbnailError),
    /// The path names something that is not a regular file: a directory, a
    /// named pipe, a device. Opening a pipe with no writer blocks forever.
    NotAFile,
    Oversize {
        byte_len: usize,
    },
}

#[derive(Debug)]
pub(in crate::render_thumb) struct StreamThumbnailRenderPlan {
    pub(in crate::render_thumb) kind: FormatKind,
    pub(in crate::render_thumb) cache_key: ThumbnailStreamCacheKey,
}

#[derive(Debug)]
pub(in crate::render_thumb) enum StreamThumbnailPreflightError {
    Oversize { byte_len: usize },
    Format(FormatError),
}

pub(in crate::render_thumb) fn thumbnail_file_metadata(
    path: &Path,
) -> Result<ThumbnailFileMetadata, ThumbnailError> {
    thumbnail_file_metadata_and_regular(path).map(|(metadata, _)| metadata)
}

/// Metadata plus whether the path is a regular file; the caller checks this
/// before opening so a pipe with no writer cannot block the read.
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

/// Whether the file differs from the preflight snapshot; a scanner still
/// writing into a watched folder moves its size or timestamp.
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

pub(in crate::render_thumb) fn input_too_large_error(byte_len: usize) -> ThumbnailError {
    ThumbnailError::Format(FormatError::Malformed {
        format: "thumbnail stream",
        offset: MAX_THUMBNAIL_INPUT_BYTES,
        reason: format!(
            "shell thumbnail input exceeds {MAX_THUMBNAIL_INPUT_BYTES} bytes (got {byte_len})"
        ),
    })
}

pub(in crate::render_thumb) fn file_too_large_error(byte_len: usize) -> ThumbnailError {
    ThumbnailError::Format(FormatError::Malformed {
        format: "thumbnail file",
        offset: MAX_THUMBNAIL_FILE_BYTES,
        reason: format!(
            "shell thumbnail file exceeds {MAX_THUMBNAIL_FILE_BYTES} bytes (got {byte_len})"
        ),
    })
}
