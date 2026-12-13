    use super::*;
    use occluview_core::test_support::binary_stl_with_header as build_binary_stl;
    use proptest::prelude::*;

    #[test]
    fn understated_triangle_counts_cannot_silently_discard_geometry() {
        let triangles = [
            [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0, 0.0, 0.0, 2.0, 1.0, 0.0, 2.0, 0.0, 1.0, 2.0],
        ];
        for declared in [0_u32, 1] {
            let mut bytes = build_binary_stl(&[0; 80], &triangles);
            bytes[80..84].copy_from_slice(&declared.to_le_bytes());
            let mesh = read_shaded(&bytes, crate::MeshShading::AsWritten);
            assert!(
                mesh.is_err() || mesh.as_ref().is_ok_and(|mesh| mesh.triangle_count() == 2),
                "declared count {declared} discarded a complete triangle"
            );
        }
    }

    /// Build an 80-byte header: ASCII `text` left-aligned, zero-padded.
    fn header_with_text(text: &str) -> [u8; 80] {
        let mut h = [0u8; 80];
        let bytes = text.as_bytes();
        let n = bytes.len().min(80);
        h[..n].copy_from_slice(&bytes[..n]);
        h
    }

    #[test]
    fn rejects_short_header() {
        let err = read(&[0u8; 10]).unwrap_err();
        assert!(matches!(err, FormatError::Truncated { got: 10, .. }));
    }

    #[test]
    fn rejects_a_declared_triangle_count_over_budget_before_checking_payload() {
        let mut bytes = vec![0_u8; FIRST_TRIANGLE_OFFSET];
        bytes[HEADER_SIZE..FIRST_TRIANGLE_OFFSET].copy_from_slice(&u32::MAX.to_le_bytes());

        let error = read(&bytes).expect_err("an inflated count must be refused before allocation");

        assert!(matches!(
            error,
            FormatError::MemoryBudgetExceeded {
                estimated_bytes,
                limit: crate::memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES,
            } if estimated_bytes > crate::memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES
        ));
    }

    #[test]
    fn decodes_a_large_valid_triangle_soup_within_the_memory_budget() {
        let count = 100_000_u32;
        let mut bytes = vec![0_u8; FIRST_TRIANGLE_OFFSET + count as usize * TRIANGLE_SIZE];
        bytes[HEADER_SIZE..FIRST_TRIANGLE_OFFSET].copy_from_slice(&count.to_le_bytes());

        let mesh = read_shaded(&bytes, crate::MeshShading::AsWritten)
            .expect("a large but bounded STL should read");

        assert_eq!(mesh.triangle_count(), count as usize);
        assert_eq!(mesh.vertices().len(), count as usize * 3);
    }

    #[test]
    fn reads_a_single_triangle() {
        // A unit triangle in the XY plane, normal +Z.
        let tri = [
            0.0, 0.0, 1.0, // normal
            0.0, 0.0, 0.0, // v0
            1.0, 0.0, 0.0, // v1
            0.0, 1.0, 0.0, // v2
        ];
        let header = header_with_text("binary stl unit triangle");
        let bytes = build_binary_stl(&header, &[tri]);
        let mesh = read(&bytes).expect("valid STL");
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.vertices().len(), 3);
        // Vertex positions round-trip.
        assert_eq!(mesh.vertices()[0].position, [0.0, 0.0, 0.0]);
        assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
        assert_eq!(mesh.vertices()[2].position, [0.0, 1.0, 0.0]);
        // Normal attached to all three corners.
        for v in mesh.vertices() {
            assert_eq!(v.normal, [0.0, 0.0, 1.0]);
        }
    }

    #[test]
    fn header_non_ascii_is_tolerated() {
        // Some scanners write binary junk in the 80-byte header.
        let mut header = [0xFFu8; 80];
        // A "solid" prefix must not route a binary file to the ASCII reader.
        header[..5].copy_from_slice(b"solid");
        let tri = [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let bytes = build_binary_stl(&header, &[tri]);
        let mesh = read(&bytes).expect("valid despite non-ASCII header");
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn tolerates_wrong_triangle_count_that_overstates() {
        let tri = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let mut bytes = build_binary_stl(&header_with_text("lying scanner header"), &[tri]);
        // Overwrite the count field to claim 5 triangles.
        bytes[80..84].copy_from_slice(&5u32.to_le_bytes());
        let mesh = read(&bytes).expect("should tolerate overstated count");
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn errors_on_truncation_inside_a_triangle() {
        // Declare 1 triangle but provide only part of its bytes.
        let mut bytes = vec![0u8; 84 + 25]; // half a triangle
        bytes[80..84].copy_from_slice(&1u32.to_le_bytes());
        let err = read(&bytes).unwrap_err();
        assert!(matches!(err, FormatError::Truncated { .. }));
    }

    #[test]
    fn reads_many_triangles() {
        let tris: Vec<[f32; 12]> = (0..10)
            .map(|i| {
                let z = i as f32;
                [0.0, 0.0, 1.0, 0.0, 0.0, z, 1.0, 0.0, z, 0.0, 1.0, z]
            })
            .collect();
        let bytes = build_binary_stl(&header_with_text("ten triangles"), &tris);
        let mesh = read(&bytes).expect("valid");
        assert_eq!(mesh.triangle_count(), 10);
        assert_eq!(mesh.vertices().len(), 30);
    }

    /// Serial reference decode, asserted equal to `read_triangles`.
    fn read_triangles_serial_reference(bytes: &[u8], count: usize) -> Result<Mesh, FormatError> {
        let mut vertices = Vec::with_capacity(count * 3);
        let mut indices = Vec::with_capacity(count * 3);
        for i in 0..count {
            let start = FIRST_TRIANGLE_OFFSET + i * TRIANGLE_SIZE;
            let (normal, [a, b, c]) = decode_triangle_record(bytes, start)?;
            let base = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
            vertices.push(Vertex::at(a).with_normal(normal));
            vertices.push(Vertex::at(b).with_normal(normal));
            vertices.push(Vertex::at(c).with_normal(normal));
            indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
        Mesh::new(Some("STL".to_string()), vertices, indices).map_err(FormatError::Core)
    }

    #[test]
    fn parallel_decode_matches_serial_reference() {
        let tris: Vec<[f32; 12]> = (0..37)
            .map(|i| {
                let z = i as f32 * 0.1;
                let n = if i % 3 == 0 {
                    [0.0, 0.0, 1.0]
                } else if i % 3 == 1 {
                    [0.0, 1.0, 0.0]
                } else {
                    [1.0, 0.0, 0.0]
                };
                [
                    n[0],
                    n[1],
                    n[2],
                    0.0,
                    0.0,
                    z,
                    1.0,
                    0.0,
                    z + 0.3,
                    0.0,
                    1.0,
                    z - 0.2,
                ]
            })
            .collect();
        let bytes = build_binary_stl(&header_with_text("parallel parity"), &tris);

        let parallel = read(&bytes).expect("parallel decode");
        let serial =
            read_triangles_serial_reference(&bytes, tris.len()).expect("serial reference decode");

        assert_eq!(parallel.vertices(), serial.vertices());
        assert_eq!(parallel.indices(), serial.indices());
    }

    proptest! {
        #[test]
        fn rejects_declared_extra_triangle_when_tail_is_partial(
            full_count in 1usize..8,
            trailing_bytes in 1usize..TRIANGLE_SIZE,
        ) {
            let tri = [
                0.0, 0.0, 1.0,
                0.0, 0.0, 0.0,
                1.0, 0.0, 0.0,
                0.0, 1.0, 0.0,
            ];
            let triangles = vec![tri; full_count];
            let mut bytes = build_binary_stl(&header_with_text("partial tail"), &triangles);
            bytes[80..84].copy_from_slice(&((full_count + 1) as u32).to_le_bytes());
            bytes.extend(std::iter::repeat_n(0u8, trailing_bytes));

            let err = read(&bytes).unwrap_err();

            prop_assert!(
                matches!(err, FormatError::Truncated { .. }),
                "expected truncated partial tail"
            );
        }
    }
