//! Cache-safe placeholder verdicts for thumbnail requests.

use crate::placeholder::{placeholder_thumbnail, PlaceholderKind};
use crate::ThumbnailError;
use occluview_formats::FormatError;
use occluview_render::ThumbnailSpec;

use super::cache::input_too_large_error;

/// Return the policy placeholder for an input that exceeds the size ceiling.
pub fn placeholder_for_oversize_input(spec: ThumbnailSpec, byte_len: usize) -> Vec<u8> {
    let error = input_too_large_error(byte_len);
    tracing::warn!(
        ?error,
        byte_len,
        "thumbnail input exceeded size policy; returning placeholder"
    );
    // Over-budget is policy, not corruption: show the plain cube.
    placeholder_thumbnail(spec)
}

/// Placeholder flavour for a failure: decode errors get the corrupt badge,
/// everything else the plain cube.
pub(super) fn placeholder_kind_for_error(error: &ThumbnailError) -> PlaceholderKind {
    match error {
        ThumbnailError::Format(format_error) => match format_error {
            FormatError::Malformed { format, .. } if format.starts_with("thumbnail") => {
                PlaceholderKind::Plain
            }
            FormatError::BadSignature { .. }
            | FormatError::Truncated { .. }
            | FormatError::Malformed { .. }
            | FormatError::Core(_) => PlaceholderKind::Corrupt,
            FormatError::Unsupported { .. }
            | FormatError::Deferred { .. }
            | FormatError::UnsafePath { .. }
            // Too large is a policy refusal: the file itself is intact.
            | FormatError::TooLarge { .. }
            | FormatError::MemoryBudgetExceeded { .. }
            | FormatError::Io(_) => PlaceholderKind::Plain,
        },
        ThumbnailError::Render(_) => PlaceholderKind::Plain,
    }
}
