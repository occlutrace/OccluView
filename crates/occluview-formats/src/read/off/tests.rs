//! Tests for the ASCII and binary OFF readers.

use std::mem::size_of;

use glam::Vec3;

use super::*;

mod free_form;

#[test]
fn understated_off_face_counts_cannot_silently_discard_geometry() {
    for declared in [0_i32, 1] {
        for binary in [false, true] {
            let bytes = if binary {
                let mut bytes = b"OFF BINARY\n".to_vec();
                for count in [3_i32, declared, 0] {
                    bytes.extend_from_slice(&count.to_be_bytes());
                }
                for coordinate in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
                    bytes.extend_from_slice(&coordinate.to_be_bytes());
                }
                for _ in 0..2 {
                    for index in [3_i32, 0, 1, 2] {
                        bytes.extend_from_slice(&index.to_be_bytes());
                    }
                    bytes.extend_from_slice(&0_i32.to_be_bytes());
                }
                bytes
            } else {
                format!("OFF\n3 {declared} 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n3 0 1 2\n").into_bytes()
            };
            let mesh = read(&bytes);
            assert!(
                mesh.is_err() || mesh.as_ref().is_ok_and(|mesh| mesh.triangle_count() == 2),
                "binary={binary}, count {declared} discarded a complete face"
            );
        }
    }
}

#[test]
fn rejects_invalid_ascii_edge_counts() {
    for count in ["1.5", "NaN", "18446744073709551616"] {
        let text = format!("OFF\n3 1 {count}\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n");
        assert!(
            read(text.as_bytes()).is_err(),
            "accepted edge count {count}"
        );
    }
}

#[test]
fn accepts_an_unknown_edge_count() {
    let text = b"OFF\n3 1 -1\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    let mesh = read(text).expect("negative ASCII edge count");
    assert_eq!(mesh.triangle_count(), 1);

    let mut bytes = b"OFF BINARY\n".to_vec();
    for count in [3_i32, 1, -1] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    for coordinate in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&coordinate.to_be_bytes());
    }
    for index in [3_i32, 0, 1, 2] {
        bytes.extend_from_slice(&index.to_be_bytes());
    }
    bytes.extend_from_slice(&0_i32.to_be_bytes());
    let mesh = read(&bytes).expect("negative binary edge count");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn a_declared_edge_count_does_not_stop_the_file_from_opening() {
    // The usual OFF cube header names its 12 edges; the format has no edge records.
    let text = b"OFF\n8 6 12\n\
        0 0 0\n1 0 0\n1 1 0\n0 1 0\n0 0 1\n1 0 1\n1 1 1\n0 1 1\n\
        4 0 3 2 1\n4 4 5 6 7\n4 0 1 5 4\n4 1 2 6 5\n4 2 3 7 6\n4 3 0 4 7\n";
    let mesh = read(text).expect("OFF cube");
    assert_eq!(mesh.vertices().len(), 8);
    assert_eq!(mesh.triangle_count(), 12);
    assert_eq!(mesh.vertices()[6].position, [1.0, 1.0, 1.0]);

    let mut bytes = b"OFF BINARY\n".to_vec();
    for count in [3_i32, 1, 3] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    for coordinate in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&coordinate.to_be_bytes());
    }
    for index in [3_i32, 0, 1, 2, 0] {
        bytes.extend_from_slice(&index.to_be_bytes());
    }
    let mesh = read(&bytes).expect("binary OFF triangle");
    assert_eq!(mesh.indices(), &[0, 1, 2]);
}

#[test]
fn data_after_the_faces_is_refused_whatever_the_edge_count_says() {
    let text = b"OFF\n3 1 1\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n2 0 1\n";
    let error = read(text).expect_err("a row after the last face");
    assert!(error.to_string().contains("data remains"), "{error}");
}

#[test]
fn bom_prefixed_ascii_off_agrees_with_format_probing() {
    let bytes = b"\xef\xbb\xbfOFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    assert_eq!(
        crate::probe::probe(Some("off"), bytes).expect("OFF signature"),
        crate::probe::FormatKind::Off
    );
    let mesh = crate::dispatch::dispatch_by_extension("off", bytes).expect("BOM-prefixed OFF");
    assert_eq!(mesh.indices(), &[0, 1, 2]);
    assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
}

#[test]
fn rejects_ascii_indices_that_are_not_unsigned_integers() {
    for index in ["-1", "1.5", "NaN", "inf", "4294967296"] {
        let text = format!("OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 {index} 1 2\n");
        assert!(read(text.as_bytes()).is_err(), "accepted index {index}");
    }
}

#[test]
fn reads_minimal_binary_off() {
    // OFF BINARY, 3 verts, 1 face, big-endian, zero face colors.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"OFF BINARY\n");
    bytes.extend_from_slice(&3i32.to_be_bytes());
    bytes.extend_from_slice(&1i32.to_be_bytes());
    bytes.extend_from_slice(&0i32.to_be_bytes());
    for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&f.to_be_bytes());
    }
    bytes.extend_from_slice(&3i32.to_be_bytes());
    bytes.extend_from_slice(&0i32.to_be_bytes());
    bytes.extend_from_slice(&1i32.to_be_bytes());
    bytes.extend_from_slice(&2i32.to_be_bytes());
    bytes.extend_from_slice(&0i32.to_be_bytes());

    let mesh = read(&bytes).expect("valid binary OFF");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
}

#[test]
fn reads_binary_off_with_a_crlf_header() {
    let mut bytes = b"OFF BINARY\r\n".to_vec();
    for count in [3_i32, 1, 0] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    for coordinate in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&coordinate.to_be_bytes());
    }
    for index in [3_i32, 0, 1, 2] {
        bytes.extend_from_slice(&index.to_be_bytes());
    }
    bytes.extend_from_slice(&0_i32.to_be_bytes());

    let mesh = read(&bytes).expect("CRLF binary OFF");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
}

#[test]
fn reads_geomview_binary_off_with_header_comment_and_face_colors() {
    let mut bytes = b"OFF BINARY # binary OFF data follows\n".to_vec();
    for count in [3_i32, 1, 0] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    for coordinate in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&coordinate.to_be_bytes());
    }
    for value in [3_i32, 0, 1, 2, 3] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    for color in [1.0_f32, 0.0, 0.0] {
        bytes.extend_from_slice(&color.to_be_bytes());
    }
    let mesh = read(&bytes).expect("Geomview binary OFF with a header comment");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
}

#[test]
fn fan_triangulates_quad() {
    let text = "OFF\n4 1 0\n0 0 0\n1 0 0\n1 1 0\n0 1 0\n4 0 1 2 3\n";
    let mesh = read(text.as_bytes()).expect("valid");
    assert_eq!(mesh.triangle_count(), 2);
}

#[test]
fn rejects_bad_signature() {
    assert!(read(b"NOTOFF...").is_err());
}

#[test]
fn rejects_truncated_header() {
    assert!(read(b"OFF BINARY\nshort").is_err());
}

#[test]
fn rejects_out_of_range_index() {
    let text = "OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 9 2\n";
    let err = read(text.as_bytes()).unwrap_err();
    assert!(matches!(
        err,
        FormatError::Core(occluview_core::CoreError::IndexOutOfRange { .. })
    ));
}

#[test]
fn tolerates_comments_and_blanks() {
    let text = "OFF\n# a comment\n\n3 1 0\n# another\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    let mesh = read(text.as_bytes()).expect("valid");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn tolerates_inline_comments_in_ascii_off() {
    let text =
        "OFF # header comment\n3 1 0 # counts\n0 0 0 # first\n1 0 0\n0 1 0\n3 0 1 2 # face\n";
    let mesh = read(text.as_bytes()).expect("inline comments are ignored");
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn degenerate_faces_still_reject_out_of_range_indices() {
    let ascii = "OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n2 0 9\n";
    assert!(matches!(
        read(ascii.as_bytes()),
        Err(FormatError::Core(
            occluview_core::CoreError::IndexOutOfRange { value: 9, .. }
        ))
    ));

    let mut bytes = b"OFF BINARY\n".to_vec();
    for count in [3_i32, 1, 0] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    for coordinate in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&coordinate.to_be_bytes());
    }
    for value in [2_i32, 0, 9, 0] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    assert!(matches!(
        read(&bytes),
        Err(FormatError::Core(
            occluview_core::CoreError::IndexOutOfRange { value: 9, .. }
        ))
    ));
}

#[test]
fn bounded_capacity_caps_an_inflated_count_but_keeps_a_truthful_one() {
    assert_eq!(bounded_capacity::<Vec3>(3, 4096), 3);
    assert_eq!(bounded_capacity::<Vec3>(4_000_000_000, 24), 2);
}

#[test]
fn the_reservation_is_bounded_by_bytes_not_elements() {
    assert_eq!(bounded_capacity::<Vec3>(1_000_000, 24_000), 2_000);
    assert_eq!(bounded_capacity::<u32>(1_000_000, 24_000), 6_000);
    // No element may reserve more than the file could hold.
    for bytes in [0usize, 1, 11, 12, 4096] {
        let reserved = bounded_capacity::<Vec3>(usize::MAX, bytes);
        assert!(reserved * size_of::<Vec3>() <= bytes);
    }
}

#[test]
fn a_zero_sized_element_reserves_at_most_the_available_bytes() {
    assert_eq!(bounded_capacity::<()>(usize::MAX, 10), 10);
    assert_eq!(bounded_capacity::<()>(3, 10), 3);
}

#[test]
fn counts_on_the_keyword_line_are_read_instead_of_an_empty_mesh() {
    let text = "OFF 3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    let mesh = read(text.as_bytes()).expect("keyword-line counts must parse");
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn the_geomview_st_marker_keeps_counts_on_the_keyword_line() {
    let text = "OFF ST 3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    let mesh = read(text.as_bytes()).expect("OFF with an ST marker");
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn a_bare_keyword_line_still_takes_the_counts_from_the_next_line() {
    let text = "OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    let mesh = read(text.as_bytes()).expect("bare keyword must still parse");
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn a_comment_between_the_keyword_and_the_counts_is_skipped() {
    let text = "OFF\n# written by a tool\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    let mesh = read(text.as_bytes()).expect("comment must be skipped");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn ascii_vertex_count_bomb_errors_without_aborting() {
    let text = "OFF\n4000000000 4000000000 0\n0 0 0\n";
    assert!(read(text.as_bytes()).is_err());
}

#[test]
fn ascii_negative_face_degree_is_rejected_not_reserved() {
    let text = "OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n-9 0 1 2\n";
    assert!(matches!(
        read(text.as_bytes()),
        Err(FormatError::Malformed { .. })
    ));
}

#[test]
fn off_structural_counts_reject_negative_binary_values() {
    for counts in [[-1i32, 0, 0], [0, -1, 0]] {
        let mut bytes = b"OFF BINARY\n".to_vec();
        for count in counts {
            bytes.extend_from_slice(&count.to_be_bytes());
        }
        assert!(
            matches!(read(&bytes), Err(FormatError::Malformed { .. })),
            "{counts:?}"
        );
    }
}

#[test]
fn off_structural_counts_reject_invalid_face_degrees() {
    for degree in ["-1", "3.5", "4294967296"] {
        let text = format!("OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n{degree} 0 1 2\n");
        assert!(
            matches!(read(text.as_bytes()), Err(FormatError::Malformed { .. })),
            "{degree}"
        );
    }
    let mut bytes = b"OFF BINARY\n".to_vec();
    for value in [0i32, 1, 0, -1] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    assert!(matches!(read(&bytes), Err(FormatError::Malformed { .. })));
}

#[test]
fn binary_vertex_count_bomb_errors_without_aborting() {
    let mut bytes = b"OFF BINARY\n".to_vec();
    bytes.extend_from_slice(&2_000_000_000i32.to_be_bytes()); // v_count
    bytes.extend_from_slice(&0i32.to_be_bytes()); // f_count
    bytes.extend_from_slice(&0i32.to_be_bytes()); // e_count
    assert!(read(&bytes).is_err());
}

#[test]
fn binary_off_with_records_after_its_faces_is_rejected() {
    let mut bytes = b"OFF BINARY\n".to_vec();
    for count in [3_i32, 1, 1] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    for coordinate in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&coordinate.to_be_bytes());
    }
    for index in [3_i32, 0, 1, 2] {
        bytes.extend_from_slice(&index.to_be_bytes());
    }
    bytes.extend_from_slice(&0_i32.to_be_bytes());
    for index in [0_i32, 1] {
        bytes.extend_from_slice(&index.to_be_bytes());
    }
    assert!(matches!(
        read(&bytes),
        Err(FormatError::Malformed { reason, .. }) if reason.contains("data remains")
    ));
}

#[test]
fn negative_binary_index_reports_the_index_byte_offset() {
    let mut bytes = b"OFF BINARY\n".to_vec();
    for count in [3_i32, 1, 0] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    for value in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    for value in [3_i32, -1, 1, 2] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes.extend_from_slice(&0_i32.to_be_bytes());
    let error = read(&bytes).expect_err("negative index");
    assert!(
        matches!(error, FormatError::Malformed { offset, .. } if offset == bytes.len() - 16),
        "{error:?}"
    );
}

#[test]
fn truncated_ascii_off_reports_the_present_byte_count() {
    for bytes in [b"OFF\n".as_slice(), b"OFF\n3 1 0\n0 0 0\n".as_slice()] {
        let error = read(bytes).expect_err("truncated ASCII OFF");
        assert!(
            matches!(error, FormatError::Truncated { expected, got, .. } if got == bytes.len() && expected == got + 1),
            "{error:?}"
        );
    }
}

#[test]
fn malformed_ascii_off_names_the_ascii_reader() {
    let error = read(b"OFF\nx 1 0\n").expect_err("bad counts line");
    assert!(
        matches!(
            error,
            FormatError::Malformed {
                format: "OFF (ascii)",
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn ascii_off_face_color_is_accepted() {
    // Geomview OFF allows an optional RGB face color after the vertex indices.
    let text = b"OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2 255 0 0\n";
    let mesh = read(text).expect("a colored ASCII OFF face is a valid OFF file");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn off_polygon_buffers_are_covered_by_the_estimate() {
    const CORNERS: usize = 50_000;
    let mut text = format!("OFF\n4 1 0\n0 0 0\n1 0 0\n1 1 0\n0 1 0\n{CORNERS}");
    for index in 0..CORNERS {
        text.push(' ');
        text.push(char::from(b'0' + (index % 4) as u8));
    }
    text.push('\n');
    let bytes = text.into_bytes();

    let mesh = read(&bytes).expect("the repeated fan polygon is read");
    assert_eq!(mesh.triangle_count(), CORNERS - 2);

    let estimate =
        crate::support::memory::estimate_file_peak_bytes(crate::probe::FormatKind::Off, &bytes, 0)
            .expect("the crafted OFF fits the import estimate");
    let corners = u64::try_from(CORNERS).expect("corner count fits");
    let buffers = corners * 4
        + corners * u64::try_from(std::mem::size_of::<Vec3>()).expect("Vec3 size fits")
        + (corners - 2)
            * u64::try_from(std::mem::size_of::<[usize; 3]>()).expect("triangle size fits");
    let held_bytes = u64::try_from(bytes.len()).expect("length fits");
    assert!(
        estimate >= held_bytes + buffers,
        "estimate {estimate} does not cover the held file plus the face buffers ({buffers} bytes)"
    );
}
