use super::super::*;
use std::fmt::Write as _;

pub(super) fn assert_vec3_close(actual: [f32; 3], expected: [f32; 3]) {
    for (a, e) in actual.into_iter().zip(expected) {
        assert!(
            (a - e).abs() < 1.0e-5,
            "expected {expected:?}, got {actual:?}"
        );
    }
}

/// Build a minimal GLB: one triangle, FLOAT VEC3 positions + UINT indices.
pub(super) fn one_triangle_glb() -> Vec<u8> {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    glb::build_glb(json, &bin)
}

/// Build one textured triangle with its raster embedded in the GLB BIN chunk.
/// `declared_mime` deliberately remains separate from the bytes so callers can
/// verify that input policy is based on the raster signature, not metadata.
pub(super) fn textured_triangle_glb(raster: &[u8], declared_mime: &str) -> Vec<u8> {
    let position_start = 0usize;
    let uv_start = position_start + 36;
    let index_start = uv_start + 24;
    // glTF bufferViews begin on four-byte boundaries. The two padding bytes
    // between U16 indices and the image are intentionally not part of a view.
    let image_start = 68usize;
    let total = image_start + raster.len();
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},
"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2,"material":0}}]}}],
"materials":[{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}],
"textures":[{{"source":0}}],"images":[{{"bufferView":3,"mimeType":"{declared_mime}"}}],
"accessors":[{{"bufferView":0,"count":3,"type":"VEC3","componentType":5126}},
             {{"bufferView":1,"count":3,"type":"VEC2","componentType":5126}},
             {{"bufferView":2,"count":3,"type":"SCALAR","componentType":5123}}],
"bufferViews":[{{"buffer":0,"byteOffset":{position_start},"byteLength":36}},
               {{"buffer":0,"byteOffset":{uv_start},"byteLength":24}},
               {{"buffer":0,"byteOffset":{index_start},"byteLength":6}},
               {{"buffer":0,"byteOffset":{image_start},"byteLength":{image_len}}}],
"buffers":[{{"byteLength":{total}}}]}}"#,
        image_len = raster.len(),
    );
    let mut bin = Vec::with_capacity(total);
    for position in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for component in position {
            bin.extend_from_slice(&component.to_le_bytes());
        }
    }
    for uv in [[0.0_f32, 0.0], [1.0, 0.0], [0.0, 1.0]] {
        for component in uv {
            bin.extend_from_slice(&component.to_le_bytes());
        }
    }
    for index in [0_u16, 1, 2] {
        bin.extend_from_slice(&index.to_le_bytes());
    }
    bin.resize(image_start, 0);
    bin.extend_from_slice(raster);
    assert_eq!(bin.len(), total);
    glb::build_glb(json.as_bytes(), &bin)
}

pub(super) fn solid_raster(format: image::ImageFormat) -> Vec<u8> {
    let image = image::RgbaImage::from_raw(1, 1, vec![255, 0, 0, 255]).expect("image dims");
    let mut output = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut output, format)
        .expect("encode test raster");
    output.into_inner()
}

pub(super) fn assert_whitelist_rejection(result: Result<Mesh, FormatError>) {
    let Err(FormatError::Malformed { reason, .. }) = result else {
        unreachable!("non-PNG/JPEG texture must be rejected, got {result:?}");
    };
    assert!(
        reason.contains("only PNG and JPEG are accepted"),
        "the rejection must be the raster allowlist, not a decoder accident: {reason}"
    );
}

/// A chain of `depth` nodes, each the single child of the previous one.
///
/// Legal glTF: no node is entered twice, so the cycle guard has nothing to say
/// about it; only the depth bound does.
pub(super) fn chain_glb(depth: usize) -> Vec<u8> {
    let mut nodes = String::new();
    for index in 0..depth {
        if index > 0 {
            nodes.push(',');
        }
        if index + 1 < depth {
            let _ = write!(nodes, "{{\"children\":[{}]}}", index + 1);
        } else {
            nodes.push_str("{}");
        }
    }
    let json = format!(
        "{{\"asset\":{{\"version\":\"2.0\"}},\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{nodes}]}}"
    );
    glb::build_glb(json.as_bytes(), &[])
}

/// Two one-triangle primitives sharing a position accessor, where the second
/// primitive's index accessor carries `corner` as its first corner.
pub(super) fn two_primitive_glb_with_index(corner: u32) -> Vec<u8> {
    let json = br#"{"asset":{"version":"2.0"},
"scenes":[{"nodes":[0]}],
"nodes":[{"mesh":0}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1},
                          {"attributes":{"POSITION":0},"indices":1}]}],
"accessors":[{"bufferView":0,"count":3,"type":"VEC3","componentType":5126},
             {"bufferView":1,"count":3,"type":"SCALAR","componentType":5125}],
"bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":12}],
"buffers":[{"byteLength":48}]}"#;
    let mut bin = Vec::new();
    for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    bin.extend_from_slice(&corner.to_le_bytes());
    bin.extend_from_slice(&1u32.to_le_bytes());
    bin.extend_from_slice(&2u32.to_le_bytes());
    glb::build_glb(json, &bin)
}
