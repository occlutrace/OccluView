//! Parse-size cutoffs for the thumbnail and preview paths, keyed by [`FormatKind`].

use occluview_formats::{FormatKind, probe};

/// Largest STL the preview reads whole.
pub const FULL_FIDELITY_STL_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// Cutoff for every other format.
pub const FULL_FIDELITY_FILE_BYTES: u64 = 40 * 1024 * 1024;

/// Largest file the thumbnail path prefers to read with the canonical reader, in bytes.
/// The thumbnail path uses this one cutoff for every format. [`full_fidelity_file_bytes`]
/// is the preview table, where STL gets a larger limit.
pub const THUMBNAIL_FULL_FIDELITY_FILE_BYTES: u64 = FULL_FIDELITY_FILE_BYTES;

/// Largest file read at full fidelity for `kind`, in bytes.
#[must_use]
pub fn full_fidelity_file_bytes(kind: FormatKind) -> u64 {
    match kind {
        FormatKind::Stl => FULL_FIDELITY_STL_FILE_BYTES,
        _ => FULL_FIDELITY_FILE_BYTES,
    }
}

/// Cutoff for a file known only by its extension; unknown extensions take the default.
/// `extension` is a bare lowercase extension without a dot, for example `stl`.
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
    fn every_kind_table_covers_every_variant() {
        assert_eq!(EVERY_KIND.len(), 6);

        for kind in [
            FormatKind::Stl,
            FormatKind::Ply,
            FormatKind::Obj,
            FormatKind::Gltf,
            FormatKind::Threemf,
            FormatKind::Off,
        ] {
            assert!(EVERY_KIND.contains(&kind), "{kind:?}");
        }
    }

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
