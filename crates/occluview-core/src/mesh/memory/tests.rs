use super::Mesh;

#[test]
fn gpu_buffer_capacity_rounds_up_to_a_power_of_two_and_saturates() {
    assert_eq!(Mesh::gpu_buffer_capacity_bytes(0), 4);
    assert_eq!(Mesh::gpu_buffer_capacity_bytes(3), 4);
    assert_eq!(Mesh::gpu_buffer_capacity_bytes(4), 4);
    assert_eq!(Mesh::gpu_buffer_capacity_bytes(5), 8);
    assert_eq!(Mesh::gpu_buffer_capacity_bytes(9), 16);
    assert_eq!(Mesh::gpu_buffer_capacity_bytes(usize::MAX), u64::MAX);
}

#[test]
fn a_large_gpu_buffer_keeps_an_eighth_of_headroom() {
    assert_eq!(Mesh::gpu_buffer_capacity_bytes(256 << 20), 256 << 20);
    // The vertex buffer of a 500 MB STL: 30 million corners of 36 bytes.
    assert_eq!(
        Mesh::gpu_buffer_capacity_bytes(1_080_000_000),
        1_215_000_000
    );
}

#[test]
fn empty_triangle_wireframe_estimate() {
    let mesh = Mesh::empty();
    assert_eq!(mesh.estimated_gpu_memory_bytes(false), 8);
    assert_eq!(
        mesh.estimated_gpu_memory_bytes(true),
        12,
        "the uploader allocates a four-byte wireframe buffer for an empty triangle mesh"
    );
}

#[test]
fn the_estimate_from_counts_of_a_2600_mb_scan_fits_an_8_gib_budget() {
    // 52 million triangles over 26 million shared vertices: 936 MB of vertices, 624 MB of
    // indices, a 3016 MB tree at its peak and 3159 MB of buffers.
    assert_eq!(
        Mesh::estimated_scene_bytes_for(52_000_000, 26_000_000),
        936_000_000 + 624_000_000 + 3_016_000_000 + 3_159_000_000
    );
}
