//! Thumbnail format inference tests for magic, extensions, and probe caps.

use occluview_formats::{FormatError, FormatKind, probe};

use super::{infer_thumbnail_format, looks_like_obj_text};

/// A record after the first probe window is not decoded.
#[test]
fn the_obj_probe_does_not_read_the_whole_file() {
    let mut bytes = vec![b'#'; 1024 * 1024];
    bytes.push(b'\n');
    bytes.extend_from_slice(b"v 0 0 0\n");

    assert!(
        !looks_like_obj_text(&bytes),
        "an OBJ record after the first probe window must not be decoded"
    );
}

#[test]
fn the_obj_probe_does_not_decode_more_than_the_record_cap() {
    let mut bytes = vec![b' '; 4096];
    bytes.extend_from_slice(b"v 0 0 0\n");
    assert!(
        !looks_like_obj_text(&bytes),
        "a record after the per-line cap must not be decoded"
    );
}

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

#[test]
fn obj_text_with_bom_before_an_indented_comment_is_detected() {
    let obj = b"\xef\xbb\xbf   # scanner metadata\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    assert!(looks_like_obj_text(obj));
    assert!(matches!(
        infer_thumbnail_format(None, obj),
        Ok(FormatKind::Obj)
    ));
}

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
fn a_binary_stl_whose_header_reads_like_obj_is_still_an_stl() {
    let mut bytes = b"g 1 arch upper".to_vec();
    bytes.resize(80, 0);
    bytes.extend_from_slice(&1u32.to_le_bytes());
    let triangle = [
        0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0,
    ];
    occluview_core::test_support::append_binary_stl_triangle(&mut bytes, &triangle);
    assert!(
        looks_like_obj_text(&bytes),
        "the fixture header must read like an OBJ group statement"
    );

    assert!(matches!(probe(Some("stl"), &bytes), Ok(FormatKind::Stl)));
    let inferred = infer_thumbnail_format(Some("stl"), &bytes);
    assert!(
        matches!(inferred, Ok(FormatKind::Stl)),
        "the picture and the viewer must read the same file the same way: {inferred:?}"
    );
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
        Err(FormatError::Unsupported)
    ));
}

#[test]
fn glb_extension_without_glb_magic_is_rejected() {
    assert!(matches!(
        infer_thumbnail_format(Some("glb"), b"not a GLB container"),
        Err(FormatError::Unsupported)
    ));
}

#[test]
fn threemf_is_deferred_for_thumbnails() {
    assert!(matches!(
        infer_thumbnail_format(Some("3mf"), &[0x50, 0x4B, 0x03, 0x04]),
        Err(FormatError::Unsupported)
    ));
}

#[test]
fn unread_containers_are_rejected_without_an_extension_hint() {
    assert!(matches!(
        infer_thumbnail_format(None, &[0x50, 0x4B, 0x03, 0x04]),
        Err(FormatError::Unsupported)
    ));
    assert!(matches!(
        infer_thumbnail_format(None, br#"{"asset":{"version":"2.0"}}"#),
        Err(FormatError::Unsupported)
    ));
}

#[test]
fn unknown_input_is_rejected() {
    assert!(matches!(
        infer_thumbnail_format(None, b"not a mesh"),
        Err(FormatError::Unsupported)
    ));
}

#[test]
fn audit_thumbnail_109_1_obj_point_and_line_records_are_detected() {
    for record in ["p 0 0 0\n", "l 1 2\n"] {
        let mut obj = String::from(record);
        obj.push_str("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
        let bytes = obj.as_bytes();

        assert!(
            looks_like_obj_text(bytes),
            "the first OBJ record {record:?} must be recognised"
        );
        assert!(
            matches!(infer_thumbnail_format(None, bytes), Ok(FormatKind::Obj)),
            "an extensionless OBJ starting with {record:?} must infer OBJ"
        );
    }
}
