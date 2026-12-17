//! Parse-size cutoffs for the thumbnail and preview paths, keyed by [`FormatKind`].

use occluview_formats::{FormatKind, probe};

/// Preview STL cutoff in bytes.
pub const FULL_FIDELITY_STL_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// Preview cutoff in bytes for non-STL formats.
pub const FULL_FIDELITY_FILE_BYTES: u64 = 40 * 1024 * 1024;

/// Thumbnail cutoff in bytes for all formats.
pub const THUMBNAIL_FULL_FIDELITY_FILE_BYTES: u64 = FULL_FIDELITY_FILE_BYTES;

/// Full-parse cutoff in bytes for `kind`.
#[must_use]
pub fn full_fidelity_file_bytes(kind: FormatKind) -> u64 {
    match kind {
        FormatKind::Stl => FULL_FIDELITY_STL_FILE_BYTES,
        _ => FULL_FIDELITY_FILE_BYTES,
    }
}

/// Cutoff for an extension, case-insensitive with optional leading dot.
#[must_use]
pub fn full_fidelity_file_bytes_for_extension(extension: &str) -> u64 {
    let extension = extension.trim_start_matches('.').to_ascii_lowercase();
    probe::by_extension(&extension).map_or(FULL_FIDELITY_FILE_BYTES, full_fidelity_file_bytes)
}

#[cfg(test)]
mod tests;
