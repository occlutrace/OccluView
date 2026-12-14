/// The OBJ probe decodes the first line, not the whole input.
#[test]
fn the_obj_probe_does_not_read_the_whole_file() {
    let mut bytes = vec![0u8; 80];
    bytes.extend_from_slice(&600_000_u32.to_le_bytes());
    bytes.resize(32 * 1024 * 1024, 0x7f);

    let started = std::time::Instant::now();
    let answer = looks_like_obj_text(&bytes);
    let elapsed = started.elapsed();

    assert!(!answer, "binary STL is not an OBJ");
    assert!(
        elapsed < std::time::Duration::from_millis(40),
        "the probe took {elapsed:?} on 32 MB; it is reading past the first \
             line again"
    );
}

/// And it still answers correctly for the format it exists to spot.
#[test]
fn a_text_obj_is_still_recognised_after_comments_and_a_bom() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice("\u{feff}".as_bytes());
    bytes.extend_from_slice(b"# exported by a scanner\r\n\r\n");
    bytes.extend_from_slice(b"v 1.0 2.0 3.0\n");
    assert!(looks_like_obj_text(&bytes));

    assert!(!looks_like_obj_text(
        b"ply\nformat binary_little_endian 1.0\n"
    ));
    assert!(!looks_like_obj_text(b""));
    assert!(!looks_like_obj_text(b"# only a comment\n"));
}

use super::*;

#[test]
fn glb_magic_wins_without_extension() {
    assert!(matches!(
        infer_thumbnail_format(None, b"glTF\x02\x00\x00\x00"),
        Ok(FormatKind::Gltf)
    ));
}

#[test]
fn binary_stl_magic_wins_over_wrong_extension() {
    assert!(matches!(
        infer_thumbnail_format(
            Some("obj"),
            &occluview_core::test_support::binary_stl(&[[0.0; 12]]),
        ),
        Ok(FormatKind::Stl)
    ));
}

#[test]
fn binary_stl_magic_wins_over_deferred_extension() {
    let bytes = occluview_core::test_support::binary_stl(&[[0.0; 12]]);
    for extension in ["3mf", "gltf"] {
        assert!(
            matches!(
                infer_thumbnail_format(Some(extension), &bytes),
                Ok(FormatKind::Stl)
            ),
            "{extension} must not defer a binary STL"
        );
    }
}

#[test]
fn obj_text_is_detected_without_extension() {
    let obj = b"# scan export\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    assert!(matches!(
        infer_thumbnail_format(None, obj),
        Ok(FormatKind::Obj)
    ));
}

#[test]
fn obj_text_with_bom_and_non_utf8_metadata_is_detected_without_extension() {
    let obj = b"\xef\xbb\xbf# scanner metadata \xFF\xFE\nmtllib scan.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";

    assert!(matches!(
        infer_thumbnail_format(None, obj),
        Ok(FormatKind::Obj)
    ));
}

#[test]
fn obj_text_with_material_prologue_is_detected_without_extension() {
    let obj = b"# scanner export\nnewmtl\tenamel\nvp 0 0 1\ncurv 0 1 1 2\nv\t0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";

    assert!(matches!(
        infer_thumbnail_format(None, obj),
        Ok(FormatKind::Obj)
    ));
}

#[test]
fn extension_selects_obj_when_magic_is_silent() {
    assert!(matches!(
        infer_thumbnail_format(Some(".OBJ"), b"not enough obj syntax"),
        Ok(FormatKind::Obj)
    ));
}

#[test]
fn gltf_json_is_deferred_for_thumbnails() {
    assert!(matches!(
        infer_thumbnail_format(Some("gltf"), br#"{"asset":{"version":"2.0"}}"#),
        Err(FormatError::Unsupported { extension }) if extension == "gltf"
    ));
}

#[test]
fn threemf_is_deferred_for_thumbnails() {
    assert!(matches!(
        infer_thumbnail_format(Some("3mf"), &[0x50, 0x4B, 0x03, 0x04]),
        Err(FormatError::Unsupported { extension }) if extension == "3mf"
    ));
}

#[test]
fn unknown_input_is_rejected() {
    assert!(matches!(
        infer_thumbnail_format(None, b"not a mesh"),
        Err(FormatError::Unsupported { .. })
    ));
}
