//! Tests for the binary PLY reader.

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

#[test]
fn a_float_declared_color_is_ignored() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element vertex 1\n\
                      property float x\nproperty float y\nproperty float z\n\
                      property float red\nproperty float green\nproperty float blue\n\
                      end_header\n"
        .to_vec();
    for value in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let parsed = header::parse(&bytes).expect("header");
    let mesh = read_le(&parsed).expect("valid");
    assert!(!mesh.has_vertex_colors());
    assert_eq!(mesh.vertices()[0].color, [255, 255, 255, 255]);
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
fn quad_fan_triangulates_in_binary() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"ply\nformat binary_little_endian 1.0\n");
    bytes.extend_from_slice(b"element vertex 4\n");
    bytes.extend_from_slice(b"property float x\nproperty float y\nproperty float z\n");
    bytes.extend_from_slice(b"element face 1\n");
    bytes.extend_from_slice(b"property list uchar int vertex_indices\n");
    bytes.extend_from_slice(b"end_header\n");
    for v in 0..4u32 {
        bytes.extend_from_slice(&(v as f32).to_le_bytes());
        bytes.extend_from_slice(&0.0_f32.to_le_bytes());
        bytes.extend_from_slice(&0.0_f32.to_le_bytes());
    }
    bytes.push(4);
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.extend_from_slice(&3u32.to_le_bytes());
    let parsed = header::parse(&bytes).expect("header");
    let mesh = read_le(&parsed).expect("valid");
    assert_eq!(mesh.triangle_count(), 2);
}

#[test]
fn consumes_face_scalar_properties_after_index_lists() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"ply\nformat binary_little_endian 1.0\n");
    bytes.extend_from_slice(b"element vertex 4\n");
    bytes.extend_from_slice(b"property float x\nproperty float y\nproperty float z\n");
    bytes.extend_from_slice(b"element face 2\n");
    bytes.extend_from_slice(b"property list uchar int vertex_indices\n");
    bytes.extend_from_slice(b"property uchar confidence\n");
    bytes.extend_from_slice(b"end_header\n");
    for v in 0..4u32 {
        bytes.extend_from_slice(&(v as f32).to_le_bytes());
        bytes.extend_from_slice(&0.0_f32.to_le_bytes());
        bytes.extend_from_slice(&0.0_f32.to_le_bytes());
    }
    bytes.push(3);
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.push(127);
    bytes.push(3);
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.extend_from_slice(&3u32.to_le_bytes());
    bytes.push(128);

    let parsed = header::parse(&bytes).expect("header");
    let mesh = read_le(&parsed).expect("valid");

    assert_eq!(mesh.triangle_count(), 2);
}

/// Refuses a huge face count instead of looping.
#[test]
fn a_face_element_with_no_property_is_refused_instead_of_spinning() {
    let bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element face 18446744073709551615\n\
                      end_header\n";
    let parsed = header::parse(bytes).expect("header");
    let error = read_le(&parsed).expect_err("a property-less face element is refused");
    assert!(
        error.to_string().contains("no property"),
        "the reason must name the shape: {error}"
    );
}

#[test]
fn a_face_element_with_no_property_and_no_rows_reads_as_empty() {
    let bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element face 0\n\
                      end_header\n";
    let parsed = header::parse(bytes).expect("header");
    let mesh = read_le(&parsed).expect("an empty face element is not an error");
    assert_eq!(mesh.triangle_count(), 0);
}

#[test]
fn a_binary_face_element_without_vertex_indices_is_refused() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element face 1\n\
                      property list uchar float texcoord\n\
                      end_header\n"
        .to_vec();
    bytes.push(1);
    bytes.extend_from_slice(&0.25_f32.to_le_bytes());
    bytes.extend_from_slice(&0.75_f32.to_le_bytes());

    let parsed = header::parse(&bytes).expect("header");
    let error = read_le(&parsed).expect_err("a face list without vertex_indices is refused");
    assert!(
        error.to_string().contains("vertex_indices"),
        "the reason must name the missing list: {error}"
    );
}

#[test]
fn binary_face_element_before_vertices_keeps_its_coordinates() {
    for endian in [Endian::Little, Endian::Big] {
        let format = match endian {
            Endian::Little => "binary_little_endian",
            Endian::Big => "binary_big_endian",
        };
        let index_bytes = |value: i32| match endian {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        };
        let float_bytes = |value: f32| match endian {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        };

        let mut bytes = format!("ply\nformat {format} 1.0\n").into_bytes();
        bytes.extend_from_slice(b"element face 1\n");
        bytes.extend_from_slice(b"property list uchar int vertex_indices\n");
        bytes.extend_from_slice(b"property list uchar float texcoord\n");
        bytes.extend_from_slice(b"element vertex 3\n");
        bytes.extend_from_slice(b"property float x\nproperty float y\nproperty float z\n");
        bytes.extend_from_slice(b"end_header\n");
        bytes.push(3);
        for corner in [0_i32, 1, 2] {
            bytes.extend_from_slice(&index_bytes(corner));
        }
        bytes.push(6);
        for coord in [0.0_f32, 1.0, 1.0, 1.0, 0.0, 0.0] {
            bytes.extend_from_slice(&float_bytes(coord));
        }
        for position in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for component in position {
                bytes.extend_from_slice(&float_bytes(component));
            }
        }

        let parsed = header::parse(&bytes).expect("header");
        let mesh = match endian {
            Endian::Little => read_le_shaded(&parsed, crate::MeshShading::Reconstructed),
            Endian::Big => read_be_shaded(&parsed, crate::MeshShading::Reconstructed),
        }
        .expect("read");

        assert!(
            mesh.has_uvs(),
            "{endian:?}: the corners' coordinates were dropped"
        );
        assert_eq!(mesh.vertices()[0].uv, [0.0, 0.0], "{endian:?}");
        assert_eq!(mesh.vertices()[2].uv, [0.0, 1.0], "{endian:?}");
    }
}

#[test]
fn binary_face_index_past_the_vertex_count_is_refused() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element vertex 3\n\
                      property float x\nproperty float y\nproperty float z\n\
                      element face 1\n\
                      property list uchar int vertex_indices\n\
                      end_header\n"
        .to_vec();
    for position in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for component in position {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
    }
    bytes.push(3);
    for index in [0_i32, 1, 9] {
        bytes.extend_from_slice(&index.to_le_bytes());
    }

    let parsed = header::parse(&bytes).expect("header");
    let err = read_le(&parsed).unwrap_err();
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
fn binary_data_after_the_declared_elements_is_refused() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n".to_vec();
    bytes.extend_from_slice(&[0_u8; 12]);
    bytes.push(1);

    let parsed = header::parse(&bytes).expect("header");
    let error = read_le(&parsed).expect_err("a byte after the declared rows");

    assert!(
        error
            .to_string()
            .contains("data remains after the declared elements"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn a_binary_unknown_element_is_refused() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nelement edge 1\nproperty float weight\nend_header\n".to_vec();
    bytes.extend_from_slice(&[0_u8; 12]);

    let parsed = header::parse(&bytes).expect("header");
    let error = read_le(&parsed).expect_err("an unknown binary element is refused");

    assert!(
        error.to_string().contains("unknown binary element"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn face_unknown_list_properties_are_consumed() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element vertex 3\n\
                      property float x\nproperty float y\nproperty float z\n\
                      element face 2\n\
                      property list uchar int vertex_indices\n\
                      property list uchar float weights\n\
                      end_header\n"
        .to_vec();
    for position in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for component in position {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
    }
    for weights in [[0.5_f32, 0.25], [0.75, 0.5]] {
        bytes.push(3);
        for index in [0_i32, 1, 2] {
            bytes.extend_from_slice(&index.to_le_bytes());
        }
        bytes.push(2);
        for weight in weights {
            bytes.extend_from_slice(&weight.to_le_bytes());
        }
    }
    let parsed = header::parse(&bytes).expect("header");
    let mesh = read_le(&parsed).expect("valid");
    assert_eq!(mesh.triangle_count(), 2);
}

#[test]
fn binary_non_finite_vertex_coordinate_is_refused() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n".to_vec();
    bytes.extend_from_slice(&f32::NAN.to_le_bytes());
    bytes.extend_from_slice(&0.0_f32.to_le_bytes());
    bytes.extend_from_slice(&0.0_f32.to_le_bytes());
    let parsed = header::parse(&bytes).expect("header");
    let error = read_le(&parsed).expect_err("a non-finite coordinate");
    assert!(
        error.to_string().contains("not finite"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn binary_integral_float_list_counts_and_indices_are_accepted() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element vertex 3\n\
                      property float x\nproperty float y\nproperty float z\n\
                      element face 1\n\
                      property list float int vertex_indices\n\
                      end_header\n"
        .to_vec();
    for position in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for component in position {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&3.0_f32.to_le_bytes());
    for index in [0_i32, 1, 2] {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    let parsed = header::parse(&bytes).expect("header");
    let mesh = read_le(&parsed).expect("integral float list count");
    assert_eq!(mesh.triangle_count(), 1);
}
