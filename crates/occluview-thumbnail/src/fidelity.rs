//! Parse-size cutoffs for the thumbnail and preview paths.
//!
//! The canonical readers materialise every triangle, so each surface reads at
//! most this many bytes whole and hands larger files to `fast_thumb`. The
//! cutoff is keyed by [`FormatKind`], never by an extension string.
//!
//! STL gets 128 MiB on the preview path; every other format gets 40 MiB on
//! both paths.

use occluview_formats::{FormatKind, probe};

/// Largest STL the preview reads whole: 128 MiB, about 2.7 million triangles,
/// one file at a time.
pub const FULL_FIDELITY_STL_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// The cutoff every other format uses: 40 MiB, roughly 420 MB of resident
/// vertices at a full read, which is the cost the limit bounds.
pub const FULL_FIDELITY_FILE_BYTES: u64 = 40 * 1024 * 1024;

/// The thumbnail's cutoff, the same for every kind: this surrogate hosts
/// several renders at once.
pub const THUMBNAIL_FULL_FIDELITY_FILE_BYTES: u64 = FULL_FIDELITY_FILE_BYTES;

/// The preview's cutoff for `kind`.
#[must_use]
pub fn full_fidelity_file_bytes(kind: FormatKind) -> u64 {
    match kind {
        FormatKind::Stl => FULL_FIDELITY_STL_FILE_BYTES,
        _ => FULL_FIDELITY_FILE_BYTES,
    }
}

/// Cutoff for a file known only by its extension; unknown extensions
/// take the default, never an unlimited read.
#[must_use]
pub fn full_fidelity_file_bytes_for_extension(extension: &str) -> u64 {
    probe::by_extension(extension).map_or(FULL_FIDELITY_FILE_BYTES, full_fidelity_file_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY_KIND: [FormatKind; 6] = [
        FormatKind::Stl,
        FormatKind::Ply,
        FormatKind::Obj,
        FormatKind::Gltf,
        FormatKind::Threemf,
        FormatKind::Off,
    ];

    #[test]
    fn only_stl_gets_the_larger_preview_cutoff() {
        for kind in EVERY_KIND {
            let expected = if kind == FormatKind::Stl {
                FULL_FIDELITY_STL_FILE_BYTES
            } else {
                FULL_FIDELITY_FILE_BYTES
            };
            assert_eq!(full_fidelity_file_bytes(kind), expected, "{kind:?}");
        }
    }

    /// Preview and thumbnail cutoffs agree except for STL.
    #[test]
    fn the_surfaces_differ_for_stl_alone() {
        for kind in EVERY_KIND {
            let preview = full_fidelity_file_bytes(kind);
            if kind == FormatKind::Stl {
                assert!(preview > THUMBNAIL_FULL_FIDELITY_FILE_BYTES, "{kind:?}");
            } else {
                assert_eq!(preview, THUMBNAIL_FULL_FIDELITY_FILE_BYTES, "{kind:?}");
            }
        }
    }

    #[test]
    fn an_unknown_extension_takes_the_default_cutoff() {
        assert_eq!(
            full_fidelity_file_bytes_for_extension("not-a-format"),
            FULL_FIDELITY_FILE_BYTES
        );
    }

    /// Every extension the viewer opens resolves to a kind, so no shipped format
    /// silently falls through to the default.
    #[test]
    fn every_open_extension_resolves_to_a_kind() {
        for extension in occluview_formats::V1_OPEN_EXTENSIONS {
            let kind = probe::by_extension(extension);
            assert!(kind.is_some(), "{extension} must resolve to a kind");
            assert_eq!(
                full_fidelity_file_bytes_for_extension(extension),
                full_fidelity_file_bytes(kind.expect("checked above")),
                "{extension}"
            );
        }
    }
}
