use super::{infer_thumbnail_format, looks_like_obj_text};
use occluview_formats::{FormatKind, probe};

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
