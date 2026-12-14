//! Size caps on thumbnail input, and the `FormatError::TooLarge` value reported when a
//! cap is exceeded.

use occluview_formats::FormatError;

use crate::ThumbnailError;

/// Largest in-memory thumbnail input accepted, in bytes.
pub const MAX_THUMBNAIL_INPUT_BYTES: usize = 192 * 1024 * 1024;

/// Largest thumbnail source file accepted from disk, in bytes.
pub const MAX_THUMBNAIL_FILE_BYTES: usize = 512 * 1024 * 1024;

/// Error for an in-memory input above [`MAX_THUMBNAIL_INPUT_BYTES`].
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
