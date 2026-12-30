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
fn audit_core_050_3_empty_triangle_wireframe_estimate() {
    let mesh = Mesh::empty();
    assert_eq!(mesh.estimated_gpu_memory_bytes(false), 8);
    assert_eq!(
        mesh.estimated_gpu_memory_bytes(true),
        12,
        "the uploader allocates a four-byte wireframe buffer for an empty triangle mesh"
    );
}
