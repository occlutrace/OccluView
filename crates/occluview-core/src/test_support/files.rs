/// JSON and BIN payloads of the shared one-triangle GLB fixture, without GLB chunk headers or
/// padding.
pub fn minimal_triangle_glb_chunks() -> (&'static [u8], Vec<u8>) {
    let json = br#"{"asset":{"version":"2.0"},
"scenes":[{"nodes":[0]}],
"nodes":[{"mesh":0}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
"accessors":[{"bufferView":0,"count":3,"type":"VEC3","componentType":5126},
             {"bufferView":1,"count":3,"type":"SCALAR","componentType":5125}],
"bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":12}],
"buffers":[{"byteLength":48}]}"#;
    let mut bin = Vec::with_capacity(48);
    for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&value.to_le_bytes());
    }
    for index in 0u32..3 {
        bin.extend_from_slice(&index.to_le_bytes());
    }
    (json, bin)
}

/// Append one binary STL triangle record: normal, three corners, and a zero attribute count.
pub fn append_binary_stl_triangle(out: &mut Vec<u8>, triangle: &[f32; 12]) {
    for &value in triangle {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&[0, 0]);
}

/// Append one binary STL facet from a normal and three corners.
pub fn append_binary_stl_facet(
    out: &mut Vec<u8>,
    normal: [f32; 3],
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
) {
    let triangle = [
        normal[0], normal[1], normal[2], a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2],
    ];
    append_binary_stl_triangle(out, &triangle);
}

/// Binary STL with a zero-filled 80-byte header.
pub fn binary_stl(triangles: &[[f32; 12]]) -> Vec<u8> {
    binary_stl_with_header(&[0; 80], triangles)
}

/// Binary STL with a caller-supplied 80-byte header and a little-endian triangle count.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the count field is a u32 and fixtures stay far below u32::MAX"
)]
pub fn binary_stl_with_header(header: &[u8; 80], triangles: &[[f32; 12]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(84 + triangles.len() * 50);
    out.extend_from_slice(header);
    out.extend_from_slice(&(triangles.len() as u32).to_le_bytes());
    for triangle in triangles {
        append_binary_stl_triangle(&mut out, triangle);
    }
    out
}
