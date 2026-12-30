//! Tests for the ASCII PLY reader.

use super::*;
use crate::ply::header::{self, Format};

fn read(parsed: &ParsedHeader<'_>) -> Result<Mesh, FormatError> {
    read_shaded(parsed, crate::MeshShading::Reconstructed)
}

fn parse_ascii_fixture(text: &str) -> ParsedHeader<'_> {
    let parsed = header::parse(text.as_bytes()).expect("header parses");
    assert_eq!(parsed.format, Format::Ascii, "test fixture must be ASCII");
    parsed
}

const COLORED_TRIANGLE: &str = "ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
element face 1
property list uchar int vertex_indices
end_header
0 0 0 255 0 0
1 0 0 0 255 0
0 1 0 0 0 255
3 0 1 2\n";

#[test]
fn a_face_element_before_the_vertices_keeps_its_coordinates() {
    // Corner indices may precede the vertices they name.
    let text = "ply\nformat ascii 1.0\n\
             element face 1\n\
             property list uchar int vertex_indices\n\
             property list uchar float texcoord\n\
             element vertex 3\n\
             property float x\nproperty float y\nproperty float z\n\
             end_header\n\
             3 0 1 2 6 0 1 1 1 0 0\n\
             0 0 0\n1 0 0\n0 1 0\n";
    let mesh = read_shaded(
        &header::parse(text.as_bytes()).expect("header"),
        crate::MeshShading::Reconstructed,
    )
    .expect("read");

    assert!(mesh.has_uvs(), "the corners' coordinates were dropped");
    assert_eq!(mesh.vertices()[0].uv, [0.0, 0.0]);
    assert_eq!(mesh.vertices()[2].uv, [0.0, 1.0]);
}

#[test]
fn reads_colored_triangle() {
    let parsed = parse_ascii_fixture(COLORED_TRIANGLE);
    let mesh = read(&parsed).expect("valid");
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.triangle_count(), 1);
    assert!(mesh.has_vertex_colors());
    assert_eq!(mesh.vertices()[0].color, [255, 0, 0, 255]);
    assert_eq!(mesh.vertices()[1].color, [0, 255, 0, 255]);
    assert_eq!(mesh.vertices()[2].color, [0, 0, 255, 255]);
}

#[test]
fn fan_triangulates_quads() {
    let ply = "ply
format ascii 1.0
element vertex 4
property float x
property float y
property float z
element face 1
property list uchar int vertex_indices
end_header
0 0 0
1 0 0
1 1 0
0 1 0
4 0 1 2 3\n";
    let parsed = parse_ascii_fixture(ply);
    let mesh = read(&parsed).expect("valid");
    assert_eq!(mesh.triangle_count(), 2);
}

#[test]
fn skips_unknown_vertex_properties() {
    // A property the field plan does not route; the row must still consume it.
    let ply = "ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property float confidence
end_header
1.0 2.0 3.0 0.9\n";
    let parsed = parse_ascii_fixture(ply);
    let mesh = read(&parsed).expect("valid");
    assert_eq!(mesh.vertices().len(), 1);
    assert_eq!(mesh.vertices()[0].position, [1.0, 2.0, 3.0]);
}

#[test]
fn reads_normals_when_present() {
    let ply = "ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property float nx
property float ny
property float nz
end_header
0 0 0 0 0 1\n";
    let parsed = parse_ascii_fixture(ply);
    let mesh = read(&parsed).expect("valid");
    assert_eq!(mesh.vertices()[0].normal, [0.0, 0.0, 1.0]);
}

#[test]
fn all_zero_authored_normals_are_reconstructed() {
    let ply = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 0 0 0\n1 0 0 0 0 0\n0 1 0 0 0 0\n3 0 1 2\n";
    let mesh = read(&parse_ascii_fixture(ply)).expect("valid");
    assert_eq!(mesh.vertices()[0].normal, [0.0, 0.0, 1.0]);
}

#[test]
fn vertices_without_colors_default_white() {
    let ply = "ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
end_header
0 0 0\n";
    let parsed = parse_ascii_fixture(ply);
    let mesh = read(&parsed).expect("valid");
    assert!(!mesh.has_vertex_colors());
    assert_eq!(mesh.vertices()[0].color, [255, 255, 255, 255]);
}

fn point_colors(ty: &str, rows: &str) -> Vec<[u8; 4]> {
    let count = rows.lines().count();
    let ply = format!(
        "ply\nformat ascii 1.0\nelement vertex {count}\n\
         property float x\nproperty float y\nproperty float z\n\
         property {ty} red\nproperty {ty} green\nproperty {ty} blue\nend_header\n{rows}"
    );
    let mesh = read(&parse_ascii_fixture(&ply)).expect("valid");
    mesh.vertices().iter().map(|vertex| vertex.color).collect()
}

#[test]
fn float_colors_span_zero_to_one() {
    for ty in ["float", "double"] {
        assert_eq!(
            point_colors(ty, "0 0 0 1 0.5 0.0\n0 0 1 1.5 -1 0.2\n"),
            [[255, 128, 0, 255], [255, 0, 51, 255]],
            "{ty}"
        );
    }
}

#[test]
fn sixteen_bit_colors_span_their_type() {
    // The first row alone would pass for 8-bit values.
    assert_eq!(
        point_colors("ushort", "0 0 0 0 255 0\n0 0 1 65535 32896 257\n"),
        [[0, 1, 0, 255], [255, 128, 1, 255]]
    );
    assert_eq!(
        point_colors("short", "0 0 0 32767 16448 -5\n"),
        [[255, 128, 0, 255]]
    );
}

#[test]
fn eight_bit_values_in_wider_integers_are_kept() {
    for ty in ["ushort", "short", "int", "uint"] {
        assert_eq!(
            point_colors(ty, "0 0 0 255 128 7\n"),
            [[255, 128, 7, 255]],
            "{ty}"
        );
    }
}

#[test]
fn a_face_list_named_vertex_index_is_read() {
    let ply = COLORED_TRIANGLE.replace("vertex_indices", "vertex_index");
    let mesh = read(&parse_ascii_fixture(&ply)).expect("valid");
    assert_eq!(mesh.indices(), [0, 1, 2]);
}

#[test]
fn face_with_texcoord_list_parses() {
    // An unconsumed texcoord list makes the next row misparse.
    let ply = "ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
element face 2
property list uchar int vertex_indices
property list uchar float texcoord
end_header
0 0 0
1 0 0
0 1 0
3 0 1 2 6 0.0 0.0 1.0 0.0 0.0 1.0
3 0 1 2 6 0.0 0.0 1.0 0.0 0.0 1.0\n";
    let parsed = parse_ascii_fixture(ply);
    let mesh = read(&parsed).expect("multi-list face must parse");
    assert_eq!(mesh.triangle_count(), 2);
}

#[test]
fn position_route_works() {
    let mut fields = VertexFields::default();
    apply_scalar(
        "1.0",
        ScalarType::Float,
        FieldPlan::Position(0),
        &mut fields,
    )
    .unwrap();
    assert_eq!(fields.position[0], 1.0);
}

#[test]
fn color_clamps_out_of_range() {
    let mut fields = VertexFields {
        color: [7; 4],
        ..VertexFields::default()
    };
    apply_scalar(
        "300",
        ScalarType::Uchar,
        FieldPlan::byte_color(0),
        &mut fields,
    )
    .unwrap();
    apply_scalar(
        "-128",
        ScalarType::Char,
        FieldPlan::byte_color(1),
        &mut fields,
    )
    .unwrap();
    assert_eq!(fields.color[0], 255);
    assert_eq!(fields.color[1], 0);
}

#[test]
fn uv_route_populates_uv_field() {
    let mut fields = VertexFields::default();
    apply_scalar("0.75", ScalarType::Float, FieldPlan::Uv(0), &mut fields).unwrap();
    apply_scalar("0.25", ScalarType::Float, FieldPlan::Uv(1), &mut fields).unwrap();
    assert_eq!(fields.uv, [0.75, 0.25]);
}

#[test]
fn ascii_row_truncation_reports_the_data_length() {
    let ply = b"ply\nformat ascii 1.0\nelement vertex 2\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n";
    let parsed = header::parse(ply).expect("header");

    let error = read_shaded(&parsed, crate::MeshShading::Reconstructed)
        .expect_err("declares two rows and provides one");

    assert!(
        matches!(error, FormatError::Truncated { expected, got, .. } if got == parsed.data.len() && expected == got + 1)
    );
}

#[test]
fn ply_with_st_vertex_properties_reads_uvs() {
    let ply = b"ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
property float s
property float t
element face 1
property list uchar uint vertex_indices
end_header
0 0 0 0.0 0.0
1 0 0 1.0 0.0
0 1 0 0.0 1.0
3 0 1 2
";
    let mesh = crate::ply::read(ply).expect("PLY should parse");
    assert!(mesh.has_uvs());
    let vs = mesh.vertices();
    assert_eq!(vs[0].uv, [0.0, 1.0]);
    assert_eq!(vs[1].uv, [1.0, 1.0]);
    assert_eq!(vs[2].uv, [0.0, 0.0]);
}

/// A property-less vertex element is refused instead of looping forever.
#[test]
fn a_vertex_element_with_no_properties_is_refused_not_allocated() {
    for header in [
        b"ply\nformat ascii 1.0\nelement vertex 18446744073709551615\nend_header\n".to_vec(),
        b"ply\nformat binary_little_endian 1.0\nelement vertex 18446744073709551615\nend_header\n"
            .to_vec(),
    ] {
        let error = crate::ply::read(&header).expect_err("a row that reads nothing is malformed");
        assert!(
            format!("{error}").contains("no scalar property"),
            "unexpected refusal: {error}"
        );
    }
}

#[test]
fn an_empty_vertex_element_still_reads() {
    let ply = b"ply\nformat ascii 1.0\nelement vertex 0\nend_header\n";
    let mesh = crate::ply::read(ply).expect("an empty scan is empty, not malformed");
    assert_eq!(mesh.vertices().len(), 0);
}

#[test]
fn an_unknown_scalar_element_with_an_overflowing_token_count_is_malformed() {
    let ply = b"ply\nformat ascii 1.0\nelement edge 18446744073709551615\nproperty float weight\nproperty float confidence\nend_header\n";

    let error = crate::ply::read(ply)
        .expect_err("an unknown element count must be rejected before it can overflow");

    assert!(
        format!("{error}").contains("too many values"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn an_ascii_face_element_with_no_property_is_refused() {
    let error = crate::ply::read(b"ply\nformat ascii 1.0\nelement face 1\nend_header\n")
        .expect_err("a face row that reads nothing is malformed");

    assert!(
        format!("{error}").contains("no property"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn an_ascii_face_without_vertex_indices_is_refused() {
    let ply = b"ply\nformat ascii 1.0\nelement face 1\nproperty list uchar float texcoord\nend_header\n1 0.5\n";

    let error = crate::ply::read(ply).expect_err("a face list that is not vertex_indices");

    assert!(error.to_string().contains("no vertex_indices"));
}

#[test]
fn ascii_face_index_past_the_vertex_count_is_refused() {
    let ply = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 9\n";
    let parsed = header::parse(ply).expect("header");
    let err = read(&parsed).unwrap_err();
    assert!(matches!(
        err,
        FormatError::Core(occluview_core::CoreError::IndexOutOfRange {
            at_index: 2,
            value: 9,
            vertex_count: 3
        })
    ));
}

#[test]
fn ascii_data_after_the_declared_elements_is_refused() {
    let ply = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0 1\n";

    let error = crate::ply::read(ply).expect_err("a value after the declared rows");

    assert!(
        error
            .to_string()
            .contains("data remains after the declared elements"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn an_ascii_unknown_element_declaring_a_list_is_refused() {
    let ply = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nelement edge 1\nproperty list uchar int endpoints\nend_header\n0 0 0\n2 0 1\n";

    let error = crate::ply::read(ply).expect_err("an unknown list element cannot be skipped");

    assert!(
        error
            .to_string()
            .contains("cannot skip unknown list element"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn face_scalar_and_unread_list_properties_are_consumed() {
    let ply = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 2\nproperty list uchar int vertex_indices\nproperty uchar confidence\nproperty list uchar float weights\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2 127 2 0.5 0.25\n3 0 1 2 128 2 0.75 0.5\n";
    let mesh = read(&parse_ascii_fixture(ply)).expect("valid");
    assert_eq!(mesh.triangle_count(), 2);
}

#[test]
fn malformed_face_scalar_and_skipped_list_values_are_refused() {
    for row in ["3 0 1 2 not-a-number 2 0.5 0.25", "3 0 1 2 127 2 0.5 nan"] {
        let ply = format!(
            "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nproperty uchar confidence\nproperty list uchar float weights\nend_header\n0 0 0\n1 0 0\n0 1 0\n{row}\n"
        );
        assert!(
            matches!(
                crate::ply::read(ply.as_bytes()),
                Err(FormatError::Malformed { .. })
            ),
            "accepted malformed face row {row:?}"
        );
    }
}

#[test]
fn an_ascii_unknown_scalar_element_is_skipped() {
    let ply = "ply\nformat ascii 1.0\nelement edge 1\nproperty int a\nproperty int b\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n4 5\n1 2 3\n";
    let mesh = read(&parse_ascii_fixture(ply)).expect("valid");
    assert_eq!(mesh.vertices()[0].position, [1.0, 2.0, 3.0]);
}

#[test]
fn ascii_non_finite_vertex_coordinate_is_refused() {
    let ply = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\nNaN 0 0\n";
    let error = crate::ply::read(ply).expect_err("a non-finite coordinate");
    assert!(
        error.to_string().contains("not finite"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn ascii_float_declared_list_counts_accept_integral_values() {
    let face = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list float int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3.0 0 1 2\n";
    let mesh = read(&parse_ascii_fixture(face)).expect("integral float face list count");
    assert_eq!(mesh.triangle_count(), 1);

    let vertex = "ply\nformat ascii 1.0\nelement vertex 1\nproperty list float int neighbors\nproperty float x\nproperty float y\nproperty float z\nend_header\n1.0 7 1 2 3\n";
    let mesh = read(&parse_ascii_fixture(vertex)).expect("integral float vertex list count");
    assert_eq!(mesh.vertices()[0].position, [1.0, 2.0, 3.0]);
}

#[test]
fn ascii_float_declared_face_indices_accept_integral_values() {
    let ply = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar float vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0.0 1.0 2.0\n";
    let mesh = read(&parse_ascii_fixture(ply)).expect("integral float face indices");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.indices(), [0, 1, 2]);
}

#[test]
fn ascii_fractional_float_face_indices_are_rejected() {
    let ply = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar float vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0.5 1.0 2.0\n";
    assert!(matches!(
        read(&parse_ascii_fixture(ply)),
        Err(FormatError::Malformed { .. })
    ));
}

#[test]
fn double_list_index_is_exact_in_ascii() {
    let mut tokens = ["16777217.0"].into_iter();
    let index = read_integral_token(&mut tokens, ScalarType::Double, 11, "list index")
        .expect("an integral double index");
    assert_eq!(index, 16_777_217);
}

#[test]
fn skipped_scalar_values_are_validated() {
    let unknown_element = "ply\nformat ascii 1.0\n\
        element vertex 1\nproperty float x\nproperty float y\nproperty float z\n\
        element edge 1\nproperty float weight\nend_header\n\
        0 0 0\nnot-a-number\n";
    assert!(
        matches!(
            read(&parse_ascii_fixture(unknown_element)),
            Err(FormatError::Malformed { .. })
        ),
        "an unknown element's float value must be numeric"
    );

    let scalar_face = "ply\nformat ascii 1.0\n\
        element vertex 3\nproperty float x\nproperty float y\nproperty float z\n\
        element face 1\nproperty uchar confidence\nend_header\n\
        0 0 0\n1 0 0\n0 1 0\nnan\n";
    assert!(
        matches!(
            read(&parse_ascii_fixture(scalar_face)),
            Err(FormatError::Malformed { .. })
        ),
        "a scalar-only face row must still be numeric"
    );
}

#[test]
fn float_colors_written_on_the_byte_scale_are_not_clipped_to_white() {
    for ty in ["float", "double"] {
        assert_eq!(
            point_colors(ty, "0 0 0 1 0 0\n0 0 1 200 100.4 0\n"),
            [[1, 0, 0, 255], [200, 100, 0, 255]],
            "{ty}"
        );
    }
}
