//! Tests for the binary STL reader, counts and shading.

use proptest::prelude::*;

use occluview_core::test_support::binary_stl_with_header as build_binary_stl;

use super::*;

/// Build an 80-byte header: ASCII `text` left-aligned, zero-padded.
fn header_with_text(text: &str) -> [u8; 80] {
    let mut h = [0u8; 80];
    let bytes = text.as_bytes();
    let n = bytes.len().min(80);
    h[..n].copy_from_slice(&bytes[..n]);
    h
}

#[test]
fn understated_triangle_counts_cannot_silently_discard_geometry() {
    let triangles = [
        [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0, 0.0, 0.0, 2.0, 1.0, 0.0, 2.0, 0.0, 1.0, 2.0],
    ];
    for declared in [0_u32, 1] {
        let mut bytes = build_binary_stl(&[0; 80], &triangles);
        bytes[80..84].copy_from_slice(&declared.to_le_bytes());
        match read_shaded(&bytes, crate::MeshShading::AsWritten) {
            Ok(mesh) => assert_eq!(
                mesh.triangle_count(),
                2,
                "declared count {declared} discarded a complete triangle"
            ),
            Err(FormatError::Malformed { .. }) => {}
            Err(other) => {
                panic!("declared count {declared} failed for an unrelated reason: {other:?}")
            }
        }
    }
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
            limit: crate::support::memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES,
        } if estimated_bytes > crate::support::memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES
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
    let tri = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let header = header_with_text("binary stl unit triangle");
    let bytes = build_binary_stl(&header, &[tri]);
    let mesh = read(&bytes).expect("valid STL");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.vertices()[0].position, [0.0, 0.0, 0.0]);
    assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
    assert_eq!(mesh.vertices()[2].position, [0.0, 1.0, 0.0]);
    for v in mesh.vertices() {
        assert_eq!(v.normal, [0.0, 0.0, 1.0]);
    }
}

#[test]
fn header_non_ascii_is_tolerated() {
    // Some scanners write binary junk in the header, and a leading "solid"
    // must still route the file to the binary reader.
    let mut header = [0xFFu8; 80];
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
    bytes[80..84].copy_from_slice(&5u32.to_le_bytes());
    let mesh = read(&bytes).expect("should tolerate overstated count");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn errors_on_truncation_inside_a_triangle() {
    let mut bytes = vec![0u8; 84 + 25];
    bytes[80..84].copy_from_slice(&1u32.to_le_bytes());
    let err = read(&bytes).unwrap_err();
    assert!(matches!(err, FormatError::Truncated { .. }));
}

#[test]
fn a_file_that_declares_a_triangle_without_its_record_is_truncated() {
    let mut bytes = vec![0_u8; FIRST_TRIANGLE_OFFSET];
    bytes[HEADER_SIZE..FIRST_TRIANGLE_OFFSET].copy_from_slice(&1_u32.to_le_bytes());

    let error = read(&bytes).expect_err("a declared triangle needs a 50-byte record");

    match error {
        FormatError::Truncated { expected, got, .. } => {
            assert_eq!(got, FIRST_TRIANGLE_OFFSET);
            assert_eq!(expected, FIRST_TRIANGLE_OFFSET + TRIANGLE_SIZE);
        }
        other => panic!("expected truncation, got {other:?}"),
    }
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

#[test]
fn trailing_bytes_after_the_declared_count_are_malformed() {
    let tri = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let mut bytes = build_binary_stl(&header_with_text("one triangle"), &[tri]);
    bytes.push(0);
    let error = read(&bytes).expect_err("a byte after the declared count must be refused");
    assert!(matches!(
        error,
        FormatError::Malformed { offset, .. } if offset == FIRST_TRIANGLE_OFFSET + TRIANGLE_SIZE
    ));
}

#[test]
fn a_non_finite_normal_is_refused() {
    let tri = [
        f32::NAN,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
    ];
    let bytes = build_binary_stl(&header_with_text("bad normal"), &[tri]);
    let error = read(&bytes).expect_err("a non-finite normal must be refused");
    assert!(matches!(error, FormatError::Malformed { .. }));
}

#[test]
fn a_binary_stl_header_starting_with_solid_still_reads_as_binary() {
    let mut header = [b' '; 80];
    header[..6].copy_from_slice(b"solid ");
    let tri = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let bytes = build_binary_stl(&header, &[tri]);
    let mesh =
        crate::stl::read(&bytes).expect("a solid-looking binary header still reads as binary");
    assert_eq!(mesh.triangle_count(), 1);
}
