use std::path::Path;
use std::time::UNIX_EPOCH;

use occluview_formats::FormatError;

use super::super::{MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES, ThumbnailError};

/// Size and modification time of one file version.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::render_thumb) struct ThumbnailFileMetadata {
    /// File length in bytes.
    pub(in crate::render_thumb) byte_len: u64,
    /// Modification time since the Unix epoch in nanoseconds, or 0 when the platform has none or it predates the epoch.
    pub(in crate::render_thumb) modified_nanos: u128,
}

/// Stat `path` and return the size and modification time from that one call.
pub(in crate::render_thumb) fn thumbnail_file_metadata(
    path: &Path,
) -> Result<ThumbnailFileMetadata, ThumbnailError> {
    thumbnail_file_metadata_and_regular(path).map(|(metadata, _)| metadata)
}

/// Like [`thumbnail_file_metadata`], plus whether the entry is a regular file. Callers reject directories and pipes because opening them can block.
pub(in crate::render_thumb) fn thumbnail_file_metadata_and_regular(
    path: &Path,
) -> Result<(ThumbnailFileMetadata, bool), ThumbnailError> {
    let metadata = std::fs::metadata(path).map_err(format_io_error)?;
    let is_regular_file = metadata.is_file();
    Ok((thumbnail_file_metadata_from_std(&metadata), is_regular_file))
}

/// Convert `std::fs::Metadata`. `modified_nanos` is 0 when the mtime is missing or before the Unix epoch.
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

/// Whether the current size or mtime differs from `measured`. An unreadable path counts as unchanged, so a transient stat error does not abort a render.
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

/// Error for a shell stream above [`MAX_THUMBNAIL_INPUT_BYTES`].
pub(in crate::render_thumb) fn input_too_large_error(byte_len: usize) -> ThumbnailError {
    ThumbnailError::Format(FormatError::TooLarge {
        bytes: u64::try_from(byte_len).unwrap_or(u64::MAX),
        limit: MAX_THUMBNAIL_INPUT_BYTES as u64,
    })
}

/// Error for a file above [`MAX_THUMBNAIL_FILE_BYTES`].
pub(in crate::render_thumb) fn file_too_large_error(byte_len: usize) -> ThumbnailError {
    ThumbnailError::Format(FormatError::TooLarge {
        bytes: u64::try_from(byte_len).unwrap_or(u64::MAX),
        limit: MAX_THUMBNAIL_FILE_BYTES as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversize_errors_report_bytes_and_limit_without_a_record_offset() {
        let cases = [
            (input_too_large_error(MAX_THUMBNAIL_INPUT_BYTES + 1), MAX_THUMBNAIL_INPUT_BYTES as u64),
            (file_too_large_error(MAX_THUMBNAIL_FILE_BYTES + 1), MAX_THUMBNAIL_FILE_BYTES as u64),
        ];
        for (error, limit) in cases {
            match error {
                ThumbnailError::Format(FormatError::TooLarge { bytes, limit: reported }) => {
                    assert_eq!(bytes, limit + 1);
                    assert_eq!(reported, limit);
                }
                other => panic!("unexpected error: {other:?}"),
            }
        }
    }
}
