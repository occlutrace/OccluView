//! Tests for the OBJ parser and its vertex, face and material syntax.

use super::*;
use crate::obj;

#[test]
fn invalid_face_attribute_indices_are_refused_without_losing_attributes() {
    let prefix = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0.25 0.75\nvn 0 0 1\n";
    for invalid in ["0", "2", "-2", "junk", "1.5", "9223372036854775808"] {
        for reference in [format!("1/{invalid}/1"), format!("1/1/{invalid}")] {
            let text = format!("{prefix}f {reference} 2/1/1 3/1/1\n");
            assert!(obj::read(text.as_bytes()).is_err(), "discarded {reference}");
        }
    }
    for reference in ["1/1/1/1", "1/1/1/"] {
        let text = format!("{prefix}f {reference} 2/1/1 3/1/1\n");
        assert!(obj::read(text.as_bytes()).is_err(), "accepted {reference}");
    }
    for reference in ["1", "1/1", "1//1", "1/-1/-1"] {
        let text = format!("{prefix}f {reference} 2/1/1 3/1/1\n");
        assert!(obj::read(text.as_bytes()).is_ok(), "refused {reference}");
    }
}

#[test]
fn rejects_non_finite_vertex_color_channels() {
    for channel in ["NaN", "inf", "-inf"] {
        let source = format!("v 0 0 0 {channel} 0.5 1.0\n");
        assert!(
            matches!(
                obj::read(source.as_bytes()),
                Err(FormatError::Malformed { format: "OBJ", .. })
            ),
            "color channel {channel} must be rejected"
        );
    }
}

fn read_obj(text: &str) -> occluview_core::Mesh {
    obj::read(text.as_bytes()).expect("OBJ should parse")
}

#[test]
fn malformed_texcoords_are_refused_without_reindexing_later_entries() {
    for malformed in ["", "junk 0", "NaN 0", "0 NaN", "0 inf", "0 junk"] {
        let source =
            format!("v 0 0 0\nv 1 0 0\nv 0 1 0\nvt {malformed}\nvt 0.25 0.75\nf 1/1 2/1 3/1\n");
        assert!(
            matches!(
                obj::read(source.as_bytes()),
                Err(FormatError::Malformed { format: "OBJ", .. })
            ),
            "malformed vt {malformed:?} must not be replaced by the next UV"
        );
    }
    let mesh = read_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0.25\nf 1/1 2/1 3/1\n");
    assert_eq!(mesh.vertices()[0].uv, [0.25, 1.0]);
}

#[test]
fn minimal_triangle() {
    let m = read_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    assert_eq!(m.triangle_count(), 1);
    assert_eq!(m.vertices().len(), 3);
    assert_eq!(m.vertices()[1].position, [1.0, 0.0, 0.0]);
}

#[test]
fn utf8_bom_before_first_vertex_is_ignored() {
    let m = read_obj("\u{feff}v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");

    assert_eq!(m.triangle_count(), 1);
    assert_eq!(m.vertices().len(), 3);
    assert_eq!(m.vertices()[0].position, [0.0, 0.0, 0.0]);
}

#[test]
fn vertex_colors_via_six_token_v() {
    // Dental CAD extension: v x y z r g b (integer 0..=255).
    let m = read_obj("v 0 0 0 255 0 0\nv 1 0 0 0 255 0\nv 0 1 0 0 0 255\nf 1 2 3\n");
    assert!(m.has_vertex_colors());
    assert_eq!(m.vertices()[0].color, [255, 0, 0, 255]);
    assert_eq!(m.vertices()[1].color, [0, 255, 0, 255]);
}

#[test]
fn vertex_colors_via_float_0_to_1() {
    let m = read_obj("v 0 0 0 1.0 0.0 0.0\nv 1 0 0 0.0 1.0 0.0\nv 0 1 0 0.0 0.0 1.0\nf 1 2 3\n");
    assert!(m.has_vertex_colors());
    assert_eq!(m.vertices()[0].color, [255, 0, 0, 255]);
    assert_eq!(m.vertices()[1].color, [0, 255, 0, 255]);
    assert_eq!(m.vertices()[2].color, [0, 0, 255, 255]);
}

#[test]
fn integer_zeros_and_ones_are_unit_colors() {
    let m = read_obj("v 0 0 0 1 0 0\nv 1 0 0 0 1 0\nv 0 1 0 0.5 1 0\nf 1 2 3\n");
    assert_eq!(m.vertices()[0].color, [255, 0, 0, 255]);
    assert_eq!(m.vertices()[1].color, [0, 255, 0, 255]);
    assert_eq!(m.vertices()[2].color, [128, 255, 0, 255]);
}

#[test]
fn byte_colors_written_by_older_versions_keep_their_values() {
    // The near-black vertices come first; the byte range shows only on the last one.
    let m = read_obj("v 0 0 0 1 0 1\nv 1 0 0 0 0 0\nv 0 1 0 210 180 2\nf 1 2 3\n");
    assert_eq!(m.vertices()[0].color, [1, 0, 1, 255]);
    assert_eq!(m.vertices()[1].color, [0, 0, 0, 255]);
    assert_eq!(m.vertices()[2].color, [210, 180, 2, 255]);
}

#[test]
fn quad_fan_triangulates() {
    let m = read_obj("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n");
    assert_eq!(m.triangle_count(), 2);
}

#[test]
fn face_with_normal_indices() {
    let m = read_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2//1 3//1\n");
    for v in m.vertices() {
        assert_eq!(v.normal, [0.0, 0.0, 1.0]);
    }
}

#[test]
fn face_with_vt_and_vn() {
    let m = read_obj(
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nf 1/1/1 2/2/1 3/3/1\n",
    );
    assert_eq!(m.triangle_count(), 1);
    assert!(m.has_uvs());
    let vs = m.vertices();
    assert_eq!(vs[0].normal, [0.0, 0.0, 1.0]);
    assert_eq!(vs[1].normal, [0.0, 0.0, 1.0]);
    assert_eq!(vs[2].normal, [0.0, 0.0, 1.0]);
    assert_eq!(vs[0].uv, [0.0, 1.0]);
    assert_eq!(vs[1].uv, [1.0, 1.0]);
    assert_eq!(vs[2].uv, [0.0, 0.0]);
}

#[test]
fn face_with_vt_only() {
    let m = read_obj(
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0.25 0.75\nvt 0.5 0.5\nvt 0.75 0.25\nf 1/1 2/2 3/3\n",
    );
    assert!(m.has_uvs());
    let vs = m.vertices();
    assert_eq!(vs[0].uv, [0.25, 0.25]);
    assert_eq!(vs[1].uv, [0.5, 0.5]);
    assert_eq!(vs[2].uv, [0.75, 0.75]);
}

#[test]
fn face_without_vt_has_no_uvs() {
    let m = read_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    assert!(!m.has_uvs());
}

#[test]
fn out_of_range_index_is_rejected() {
    let err = obj::read(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 4 3\n").unwrap_err();
    assert!(matches!(
        err,
        FormatError::Core(occluview_core::CoreError::IndexOutOfRange { .. })
    ));
}

#[test]
fn malformed_face_reports_the_byte_offset_of_its_line() {
    let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 x\n";
    let line_start = text.find("f 1 2 x").expect("face line");
    let error = obj::read(text.as_bytes()).expect_err("malformed face");
    assert!(matches!(
        error,
        FormatError::Malformed { offset, .. } if offset == line_start
    ));
}

#[test]
fn out_of_range_index_reports_the_face_corner_position() {
    let error = obj::read(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 9\n").expect_err("out of range index");
    assert!(matches!(
        error,
        FormatError::Core(occluview_core::CoreError::IndexOutOfRange {
            at_index: 2,
            value: 8,
            vertex_count: 3,
        })
    ));
}

#[test]
fn negative_relative_indices() {
    // Spec: negative indices are relative to the end of the current list.
    let m = read_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n");
    assert_eq!(m.triangle_count(), 1);
    assert_eq!(m.vertices()[0].position, [0.0, 0.0, 0.0]);
}

#[test]
fn zero_index_rejected() {
    let err = obj::read(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 0 1 2\n").unwrap_err();
    assert!(matches!(err, FormatError::Malformed { .. }));
}

#[test]
fn comments_and_unknown_directives_tolerated() {
    // Dental CAD software's files are full of metadata comments.
    let text = "# Dental CAD Suite Export - v8349
# Mesh-OBJ-File Version: 2.7
# Mesh: (3 Vertices, 1 Triangles)
o \"upper\"
s on
g ID0 NID0
custom_directive foo bar
v 0 0 0
v 1 0 0
v 0 1 0
f 1 2 3\n";
    let m = read_obj(text);
    assert_eq!(m.triangle_count(), 1);
}

#[test]
fn non_utf8_rejected() {
    let mut bytes = b"v 0 0 0\n".to_vec();
    bytes.push(0xFF);
    assert!(obj::read(&bytes).is_err());
}

#[test]
fn resolves_one_based_and_negative_indices() {
    assert_eq!(resolve_obj_index("1", 5, 0, 0, "").unwrap(), 0);
    assert_eq!(resolve_obj_index("5", 5, 0, 0, "").unwrap(), 4);
    assert_eq!(resolve_obj_index("-1", 5, 0, 0, "").unwrap(), 4);
    assert_eq!(resolve_obj_index("-5", 5, 0, 0, "").unwrap(), 0);
    assert!(resolve_obj_index("6", 5, 0, 0, "").is_err());
    assert!(resolve_obj_index("0", 5, 0, 0, "").is_err());
}

#[test]
fn a_face_index_that_cannot_address_a_vertex_is_refused() {
    assert!(resolve_obj_index("4294967297", 3, 0, 0, "").is_err());
    assert!(resolve_obj_index("-4294967297", 3, 0, 0, "").is_err());
    assert!(obj::read(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 4294967297 2 3\n").is_err());
    assert!(obj::read(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -4294967297 2 3\n").is_err());
}

/// Face corners become vertices, so the builder must refuse a mesh that outgrows its file.
#[test]
fn a_file_of_face_corners_cannot_outgrow_itself_without_limit() {
    use std::fmt::Write as _;
    let mut obj = String::new();
    for index in 0..100 {
        let _ignored = writeln!(obj, "v {}.0 {}.0 {}.0", index % 7, index % 5, index % 3);
    }
    for _ in 0..40_000 {
        obj.push_str("f 1 2 3\n");
    }
    let error = super::super::read(obj.as_bytes()).expect_err("a mesh many times its file");
    assert!(
        format!("{error}").contains("outgrew its source"),
        "unexpected error: {error}"
    );
}

#[test]
fn a_face_with_fewer_than_three_corners_is_malformed() {
    for face in ["f", "f 1", "f 1 2"] {
        let source = format!("v 0 0 0\nv 1 0 0\nv 0 1 0\n{face}\n");
        assert!(
            matches!(
                obj::read(source.as_bytes()),
                Err(FormatError::Malformed { format: "OBJ", .. })
            ),
            "face {face:?} must be malformed"
        );
    }
}

#[test]
fn vertex_colors_clamp_and_round_out_of_range_channels() {
    let m = read_obj("v 0 0 0 300 -5 128\nv 1 0 0 2.0 -1.0 0.5\nv 0 1 0 0 0 0\nf 1 2 3\n");
    assert_eq!(m.vertices()[0].color, [255, 0, 128, 255]);
    assert_eq!(m.vertices()[1].color, [255, 0, 128, 255]);
}

#[test]
fn non_finite_vertex_and_normal_coordinates_are_refused() {
    for source in ["v NaN 0 0\n", "v 0 inf 0\n", "vn 0 0 -inf\n"] {
        assert!(
            matches!(
                obj::read(source.as_bytes()),
                Err(FormatError::Malformed { format: "OBJ", .. })
            ),
            "source {source:?} must be refused"
        );
    }
}

#[test]
fn inline_comments_after_directives_are_ignored() {
    let m = read_obj("v 0 0 0 # origin\nv 1 0 0 # x\nv 0 1 0 # y\nf 1 2 3 # triangle\n");
    assert_eq!(m.triangle_count(), 1);
}
