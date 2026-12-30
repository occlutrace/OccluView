//! Binary PLY element row and validation tests.

use super::*;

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

/// A triangle with a scalar-only element before, between and after the vertices and faces.
fn triangle_among_extra_elements(big_endian: bool) -> Vec<u8> {
    let format = if big_endian { "big" } else { "little" };
    let mut bytes = format!(
        "ply\nformat binary_{format}_endian 1.0\n\
         element camera 1\nproperty double view\nproperty uchar id\n\
         element vertex 3\nproperty float x\nproperty float y\nproperty float z\n\
         element material 0\nproperty int shine\n\
         element edge 2\nproperty int vertex1\nproperty int vertex2\nproperty ushort crease\n\
         element face 1\nproperty list uchar int vertex_indices\n\
         element label 1\nproperty float weight\nend_header\n"
    )
    .into_bytes();
    let push4 = |bytes: &mut Vec<u8>, value: u32| {
        bytes.extend_from_slice(&if big_endian {
            value.to_be_bytes()
        } else {
            value.to_le_bytes()
        });
    };
    bytes.extend_from_slice(&[7; 9]);
    for coordinate in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        push4(&mut bytes, coordinate.to_bits());
    }
    bytes.extend_from_slice(&[9; 2 * 10]);
    bytes.push(3);
    for index in [0, 1, 2] {
        push4(&mut bytes, index);
    }
    push4(&mut bytes, f32::NAN.to_bits());
    bytes
}

#[test]
fn binary_elements_other_than_vertices_and_faces_are_skipped() {
    for big_endian in [false, true] {
        let mesh = crate::ply::read(&triangle_among_extra_elements(big_endian))
            .expect("extra elements carry no surface");
        assert_eq!(mesh.indices(), &[0, 1, 2]);
        assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
        assert_eq!(mesh.vertices()[2].position, [0.0, 1.0, 0.0]);
    }
}

#[test]
fn a_truncated_or_oversized_extra_element_is_refused() {
    let mut bytes = triangle_among_extra_elements(false);
    bytes.truncate(bytes.len() - 1);
    assert!(matches!(
        crate::ply::read(&bytes),
        Err(FormatError::Truncated { .. })
    ));

    let header = format!(
        "ply\nformat binary_little_endian 1.0\nelement edge {}\nproperty double weight\n\
         element vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n",
        usize::MAX
    );
    let mut bytes = header.into_bytes();
    bytes.extend_from_slice(&[0; 12]);
    let parsed = header::parse(&bytes).expect("header");
    assert!(matches!(
        read_le(&parsed),
        Err(FormatError::Truncated { .. })
    ));
}

#[test]
fn an_extra_element_with_a_list_is_refused_since_it_may_hold_surface() {
    // Triangle strips are a list element: skipping them would open the file without its faces.
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nelement tristrips 1\nproperty list int int vertex_indices\nend_header\n".to_vec();
    bytes.extend_from_slice(&[0; 16]);

    let parsed = header::parse(&bytes).expect("header");
    let error = read_le(&parsed).expect_err("a list element is refused, as in ASCII");
    assert!(
        error.to_string().contains("unknown list element"),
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
