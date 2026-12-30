//! Tests for the PLY import memory estimates.

#[test]
fn estimate_covers_vertex_vec_capacity() {
    const VERTICES: usize = 1_025;
    let mut bytes = format!(
        "ply\nformat binary_little_endian 1.0\nelement vertex {VERTICES}\n\
         property float x\nend_header\n"
    )
    .into_bytes();
    for _ in 0..VERTICES {
        bytes.extend_from_slice(&0.0_f32.to_le_bytes());
    }
    let mesh = crate::ply::read(&bytes).expect("a valid point-cloud PLY is read");
    assert_eq!(mesh.vertices().len(), VERTICES);

    let estimate =
        crate::support::memory::estimate_file_peak_bytes(crate::probe::FormatKind::Ply, &bytes, 0)
            .expect("the crafted PLY fits the import estimate");
    let held_bytes = u64::try_from(bytes.len()).expect("length fits");
    let capacity =
        crate::support::memory::vec_capacity_for_pushes::<occluview_core::Vertex>(VERTICES);
    let vertex_bytes = u64::try_from(capacity).expect("capacity fits")
        * u64::try_from(size_of::<occluview_core::Vertex>()).expect("vertex size fits");
    assert!(
        estimate >= held_bytes + vertex_bytes,
        "estimate {estimate} does not cover the held file plus a {capacity}-slot Vertex buffer \
         ({vertex_bytes} bytes)"
    );
}

#[test]
fn estimate_covers_rows_before_list_only_vertex() {
    const VERTICES: usize = 1_024;
    let mut bytes = format!(
        "ply\nformat ascii 1.0\nelement vertex {VERTICES}\n\
         property float x\n\
         element vertex 1\n\
         property list uchar int neighbors\nend_header\n"
    )
    .into_bytes();
    bytes.extend_from_slice(&b"0\n".repeat(VERTICES));
    let error = crate::ply::read(&bytes).expect_err("a list-only vertex row is refused");
    assert!(
        error.to_string().contains("no scalar property"),
        "unexpected refusal: {error}"
    );

    let estimate =
        crate::support::memory::estimate_file_peak_bytes(crate::probe::FormatKind::Ply, &bytes, 0)
            .expect("the crafted PLY fits the import estimate");
    let held_bytes = u64::try_from(bytes.len()).expect("length fits");
    let capacity =
        crate::support::memory::vec_capacity_for_pushes::<occluview_core::Vertex>(VERTICES);
    let vertex_bytes = u64::try_from(capacity).expect("capacity fits")
        * u64::try_from(size_of::<occluview_core::Vertex>()).expect("vertex size fits");
    assert!(
        estimate >= held_bytes + vertex_bytes,
        "estimate {estimate} does not cover the held file plus the {capacity} typed rows \
         ({vertex_bytes} bytes) read before the list-only vertex is refused"
    );
}
