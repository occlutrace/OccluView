use super::*;

const EVERY_KIND: [FormatKind; 6] = [
    FormatKind::Stl,
    FormatKind::Ply,
    FormatKind::Obj,
    FormatKind::Gltf,
    FormatKind::Threemf,
    FormatKind::Off,
];

fn variant_index(kind: FormatKind) -> usize {
    match kind {
        FormatKind::Stl => 0,
        FormatKind::Ply => 1,
        FormatKind::Obj => 2,
        FormatKind::Gltf => 3,
        FormatKind::Threemf => 4,
        FormatKind::Off => 5,
    }
}

#[test]
fn every_kind_table_covers_every_variant() {
    let mut seen = [false; 6];
    for kind in EVERY_KIND {
        let index = variant_index(kind);
        assert!(!seen[index], "duplicate kind {kind:?}");
        seen[index] = true;
    }
    assert!(seen.iter().all(|covered| *covered), "missing variant");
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
fn an_uppercase_or_dotted_extension_takes_the_same_cutoff() {
    for extension in [".STL", "STL", "Stl"] {
        assert_eq!(
            full_fidelity_file_bytes_for_extension(extension),
            FULL_FIDELITY_STL_FILE_BYTES,
            "{extension}"
        );
    }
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
