//! Tests for the binary PLY reader.

mod elements;

use super::*;
use crate::ply::header::{self, Format};

fn read_le(parsed: &ParsedHeader<'_>) -> Result<Mesh, FormatError> {
    read_le_shaded(parsed, crate::MeshShading::Reconstructed)
}

fn read_be(parsed: &ParsedHeader<'_>) -> Result<Mesh, FormatError> {
    read_be_shaded(parsed, crate::MeshShading::Reconstructed)
}

#[test]
fn binary_list_indices_reject_negative_and_fractional_values() {
    for endian in [Endian::Little, Endian::Big] {
        let bytes = if endian == Endian::Little {
            (-1i32).to_le_bytes()
        } else {
            (-1i32).to_be_bytes()
        };
        assert!(read_u32_field(&mut Cursor::new(&bytes, endian), ScalarType::Int).is_err());
        for value in [-1.0f32, 1.5, 4_294_967_296.0] {
            let bytes = if endian == Endian::Little {
                value.to_le_bytes()
            } else {
                value.to_be_bytes()
            };
            assert!(
                read_u32_field(&mut Cursor::new(&bytes, endian), ScalarType::Float).is_err(),
                "{value}"
            );
        }
    }
}

#[test]
fn binary_list_counts_reject_negative_values() {
    const FACE_ROW_BYTES: usize = 1 + 3 * 4;
    let original = colored_triangle_le();
    let header_end = original
        .windows(b"end_header\n".len())
        .position(|w| w == b"end_header\n")
        .expect("header")
        + b"end_header\n".len();
    let header = std::str::from_utf8(&original[..header_end])
        .expect("header")
        .replace("list uchar int", "list char int");
    let mut bytes = header.into_bytes();
    bytes.extend_from_slice(&original[header_end..]);
    // The face row is the last 13 bytes: one count byte plus three u32 indices.
    let face_count_at = bytes.len() - FACE_ROW_BYTES;
    assert_eq!(
        bytes[face_count_at], 3,
        "the patched byte is the face count"
    );
    bytes[face_count_at] = 255;
    assert!(read_le(&header::parse(&bytes).expect("header")).is_err());
}

fn colored_triangle_le() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"ply\nformat binary_little_endian 1.0\n");
    out.extend_from_slice(b"element vertex 3\n");
    out.extend_from_slice(b"property float x\nproperty float y\nproperty float z\n");
    out.extend_from_slice(b"property uchar red\nproperty uchar green\nproperty uchar blue\n");
    out.extend_from_slice(b"element face 1\n");
    out.extend_from_slice(b"property list uchar int vertex_indices\n");
    out.extend_from_slice(b"end_header\n");
    out.extend_from_slice(&0.0_f32.to_le_bytes());
    out.extend_from_slice(&0.0_f32.to_le_bytes());
    out.extend_from_slice(&0.0_f32.to_le_bytes());
    out.push(255);
    out.push(0);
    out.push(0);
    out.extend_from_slice(&1.0_f32.to_le_bytes());
    out.extend_from_slice(&0.0_f32.to_le_bytes());
    out.extend_from_slice(&0.0_f32.to_le_bytes());
    out.push(0);
    out.push(255);
    out.push(0);
    out.extend_from_slice(&0.0_f32.to_le_bytes());
    out.extend_from_slice(&1.0_f32.to_le_bytes());
    out.extend_from_slice(&0.0_f32.to_le_bytes());
    out.push(0);
    out.push(0);
    out.push(255);
    out.push(3);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out
}

#[test]
fn reads_binary_le_colored_triangle() {
    let bytes = colored_triangle_le();
    let parsed = header::parse(&bytes).expect("header");
    assert_eq!(parsed.format, Format::BinaryLittleEndian);
    let mesh = read_le(&parsed).expect("valid");
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.triangle_count(), 1);
    assert!(mesh.has_vertex_colors());
    assert_eq!(mesh.vertices()[0].color, [255, 0, 0, 255]);
    assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
}

#[test]
fn binary_zero_authored_normals_are_reconstructed() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element vertex 3\n\
                      property float x\nproperty float y\nproperty float z\n\
                      property float nx\nproperty float ny\nproperty float nz\n\
                      element face 1\n\
                      property list uchar int vertex_indices\n\
                      end_header\n"
        .to_vec();
    for position in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for component in position {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
        for component in [0.0_f32; 3] {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
    }
    bytes.push(3);
    for index in [0_i32, 1, 2] {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    let parsed = header::parse(&bytes).expect("header");
    let mesh = read_le(&parsed).expect("valid");
    assert_eq!(mesh.vertices()[0].normal, [0.0, 0.0, 1.0]);
}

fn binary_point_color(format: &str, ty: &str, channels: &[u8]) -> [u8; 4] {
    let mut bytes = format!(
        "ply\nformat {format} 1.0\nelement vertex 1\n\
         property float x\nproperty float y\nproperty float z\n\
         property {ty} red\nproperty {ty} green\nproperty {ty} blue\nend_header\n"
    )
    .into_bytes();
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(channels);
    crate::ply::read(&bytes).expect("valid").vertices()[0].color
}

#[test]
fn float_colors_span_zero_to_one() {
    let values = [1.0_f32, 0.5, 0.0];
    let little = values.map(f32::to_le_bytes).concat();
    let big = values.map(f32::to_be_bytes).concat();
    let expected = [255, 128, 0, 255];
    assert_eq!(
        binary_point_color("binary_little_endian", "float", &little),
        expected
    );
    assert_eq!(
        binary_point_color("binary_big_endian", "float", &big),
        expected
    );
}

#[test]
fn sixteen_bit_colors_span_their_type() {
    for (values, expected) in [
        ([65_535_u16, 32_896, 257], [255, 128, 1, 255]),
        ([255, 128, 7], [255, 128, 7, 255]),
    ] {
        let little = values.map(u16::to_le_bytes).concat();
        let big = values.map(u16::to_be_bytes).concat();
        assert_eq!(
            binary_point_color("binary_little_endian", "ushort", &little),
            expected
        );
        assert_eq!(
            binary_point_color("binary_big_endian", "ushort", &big),
            expected
        );
    }
}

#[test]
fn a_face_list_named_vertex_index_is_read() {
    let original = colored_triangle_le();
    let name = b"vertex_indices";
    let at = original
        .windows(name.len())
        .position(|window| window == name)
        .expect("list name");
    let mut bytes = original[..at].to_vec();
    bytes.extend_from_slice(b"vertex_index");
    bytes.extend_from_slice(&original[at + name.len()..]);
    let mesh = read_le(&header::parse(&bytes).expect("header")).expect("valid");
    assert_eq!(mesh.indices(), [0, 1, 2]);
}

#[test]
fn reads_binary_be_colored_triangle() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"ply\nformat binary_big_endian 1.0\n");
    bytes.extend_from_slice(b"element vertex 3\n");
    bytes.extend_from_slice(b"property float x\nproperty float y\nproperty float z\n");
    bytes.extend_from_slice(b"property uchar red\nproperty uchar green\nproperty uchar blue\n");
    bytes.extend_from_slice(b"element face 1\n");
    bytes.extend_from_slice(b"property list uchar int vertex_indices\n");
    bytes.extend_from_slice(b"end_header\n");
    for (position, color) in [
        ([0.0_f32, 0.0, 0.0], [255_u8, 0, 0]),
        ([1.0, 0.0, 0.0], [0, 255, 0]),
        ([0.0, 1.0, 0.0], [0, 0, 255]),
    ] {
        for component in position {
            bytes.extend_from_slice(&component.to_be_bytes());
        }
        bytes.extend_from_slice(&color);
    }
    bytes.push(3);
    for index in [0_u32, 1, 2] {
        bytes.extend_from_slice(&index.to_be_bytes());
    }

    let parsed = header::parse(&bytes).expect("header");
    assert_eq!(parsed.format, Format::BinaryBigEndian);
    let mesh = read_be(&parsed).expect("valid");

    assert_eq!(mesh.triangle_count(), 1);
    assert!(mesh.has_vertex_colors());
    assert_eq!(mesh.vertices()[0].color, [255, 0, 0, 255]);
    assert_eq!(mesh.vertices()[1].color, [0, 255, 0, 255]);
    assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
}

#[test]
fn detects_truncation_in_vertex_data() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"ply\nformat binary_little_endian 1.0\n");
    bytes.extend_from_slice(b"element vertex 3\n");
    bytes.extend_from_slice(b"property float x\nproperty float y\nproperty float z\n");
    bytes.extend_from_slice(b"end_header\n");
    bytes.extend_from_slice(&1.0_f32.to_le_bytes());
    bytes.extend_from_slice(&2.0_f32.to_le_bytes());
    bytes.extend_from_slice(&3.0_f32.to_le_bytes());
    let parsed = header::parse(&bytes).expect("header");
    let err = read_le(&parsed).unwrap_err();
    assert!(matches!(err, FormatError::Truncated { .. }));
}

#[test]
fn binary_reads_every_scalar_type_in_both_endians() {
    for endian in [Endian::Little, Endian::Big] {
        let format = match endian {
            Endian::Little => "binary_little_endian",
            Endian::Big => "binary_big_endian",
        };
        let i16_bytes = |value: i16| match endian {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        };
        let u16_bytes = |value: u16| match endian {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        };
        let u32_bytes = |value: u32| match endian {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        };
        let f64_bytes = |value: f64| match endian {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        };
        let mut bytes = format!(
            "ply\nformat {format} 1.0\nelement vertex 1\n\
             property short x\nproperty ushort y\nproperty uint z\n\
             property double s\nproperty double t\nend_header\n"
        )
        .into_bytes();
        bytes.extend_from_slice(&i16_bytes(-3));
        bytes.extend_from_slice(&u16_bytes(65_535));
        bytes.extend_from_slice(&u32_bytes(4_000_000_000));
        bytes.extend_from_slice(&f64_bytes(0.5));
        bytes.extend_from_slice(&f64_bytes(0.25));

        let parsed = header::parse(&bytes).expect("header");
        let mesh = match endian {
            Endian::Little => read_le_shaded(&parsed, crate::MeshShading::Reconstructed),
            Endian::Big => read_be_shaded(&parsed, crate::MeshShading::Reconstructed),
        }
        .expect("read");

        assert_eq!(
            mesh.vertices()[0].position,
            [-3.0, 65_535.0, 4_000_000_000.0],
            "{endian:?}"
        );
        assert_eq!(mesh.vertices()[0].uv, [0.5, 0.75], "{endian:?}");
    }
}

#[test]
fn binary_double_coordinate_beyond_f32_range_is_refused() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element vertex 1\n\
                      property double x\nproperty double y\nproperty double z\n\
                      end_header\n"
        .to_vec();
    bytes.extend_from_slice(&(f64::from(f32::MAX) * 2.0).to_le_bytes());
    bytes.extend_from_slice(&0.0_f64.to_le_bytes());
    bytes.extend_from_slice(&0.0_f64.to_le_bytes());
    let parsed = header::parse(&bytes).expect("header");
    let error = read_le(&parsed).expect_err("a double beyond f32 range");
    assert!(
        error.to_string().contains("not finite"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn double_list_index_is_exact_in_binary() {
    let bytes = 16_777_217.0_f64.to_le_bytes();
    let mut cursor = Cursor::new(&bytes, Endian::Little);
    let index = read_u32_field(&mut cursor, ScalarType::Double).expect("an integral double index");
    assert_eq!(index, 16_777_217);
}

#[test]
fn face_row_offset_points_at_row_start() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element face 1\n\
                      property list uchar int vertex_indices\n\
                      element vertex 3\n\
                      property float x\nproperty float y\nproperty float z\n\
                      end_header\n"
        .to_vec();
    bytes.push(3);
    for index in [0_i32, 1, 2] {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    let parsed = header::parse(&bytes).expect("header");
    let mut builder = MeshBuilder::new();
    let mut faces = Faces::new(&parsed.elements, "PLY (binary)", false, false);
    let mut cursor = Cursor::new(parsed.data, Endian::Little);
    read_faces(&mut cursor, &parsed.elements[0], &mut builder, &mut faces).expect("face row");
    assert_eq!(
        faces.sink.rows[0].offset, 0,
        "the face row starts at data byte 0"
    );
}

#[test]
fn binary_float_colors_on_the_byte_scale_are_not_clipped_to_white() {
    let channels: Vec<u8> = [200.0_f32, 100.4, 0.0]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    assert_eq!(
        binary_point_color("binary_little_endian", "float", &channels),
        [200, 100, 0, 255]
    );
}
