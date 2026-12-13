    use super::*;
    use crate::ply::header::{self, Format};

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
        let prefix = bytes.len() - 13;
        bytes[prefix] = 255;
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
        // 3 vertices: (0,0,0) red, (1,0,0) green, (0,1,0) blue.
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
        // One face: 3 indices.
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
    fn reads_binary_be_colored_triangle() {
        // One vertex, big-endian.
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"ply\nformat binary_big_endian 1.0\n");
        bytes.extend_from_slice(b"element vertex 1\n");
        bytes.extend_from_slice(b"property float x\nproperty float y\nproperty float z\n");
        bytes.extend_from_slice(b"end_header\n");
        bytes.extend_from_slice(&1.0_f32.to_be_bytes());
        bytes.extend_from_slice(&2.0_f32.to_be_bytes());
        bytes.extend_from_slice(&3.0_f32.to_be_bytes());
        let parsed = header::parse(&bytes).expect("header");
        assert_eq!(parsed.format, Format::BinaryBigEndian);
        let mesh = read_be(&parsed).expect("valid");
        assert_eq!(mesh.vertices()[0].position, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn detects_truncation_in_vertex_data() {
        // Header declares 3 vertices but data has only 1.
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
        bytes.push(4); // polygon count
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

    /// A property-less `face` with a huge count must fail instead of spinning;
    /// the test fails by timing out if the reader loops.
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

    /// A property-less `face` element that declares no rows is harmless: there
    /// is nothing to read and nothing to reject.
    #[test]
    fn a_face_element_with_no_property_and_no_rows_reads_as_empty() {
        let bytes = b"ply\nformat binary_little_endian 1.0\n\
                      element face 0\n\
                      end_header\n";
        let parsed = header::parse(bytes).expect("header");
        let mesh = read_le(&parsed).expect("an empty face element is not an error");
        assert_eq!(mesh.triangle_count(), 0);
    }
