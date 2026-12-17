use core::mem::{offset_of, size_of};

use occluview_core::Vertex;

use super::{GpuMesh, wireframe_indices_for_triangle_mesh};

#[test]
fn wireframe_indices_expand_triangles_to_line_pairs() {
    let indices = wireframe_indices_for_triangle_mesh(&[0, 1, 2, 2, 1, 3]);

    assert_eq!(indices, vec![0, 1, 1, 2, 2, 0, 2, 1, 1, 3, 3, 2]);
}

#[test]
fn a_trailing_index_run_that_cannot_form_a_triangle_is_ignored() {
    let indices = wireframe_indices_for_triangle_mesh(&[0, 1, 2, 3]);

    assert_eq!(indices, vec![0, 1, 1, 2, 2, 0]);
}

#[test]
fn vertex_layout_matches_the_cpu_vertex() {
    let layout = GpuMesh::vertex_layout();
    assert_eq!(layout.array_stride, size_of::<Vertex>() as u64);

    let expected = [
        (
            offset_of!(Vertex, position),
            0,
            wgpu::VertexFormat::Float32x3,
        ),
        (offset_of!(Vertex, normal), 1, wgpu::VertexFormat::Float32x3),
        (offset_of!(Vertex, color), 2, wgpu::VertexFormat::Uint8x4),
        (offset_of!(Vertex, uv), 3, wgpu::VertexFormat::Float32x2),
    ];
    assert_eq!(layout.attributes.len(), expected.len());
    for (attribute, (offset, shader_location, format)) in layout.attributes.iter().zip(expected) {
        assert_eq!(
            (
                attribute.offset,
                attribute.shader_location,
                attribute.format
            ),
            (offset as u64, shader_location, format)
        );
    }
}
