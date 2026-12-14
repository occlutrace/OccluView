use std::fmt::Write as _;

use occluview_core::Mesh;

use crate::error::FormatError;
use crate::gltf::glb;

pub(super) fn assert_vec3_close(actual: [f32; 3], expected: [f32; 3]) {
    for (a, e) in actual.into_iter().zip(expected) {
        assert!(
            (a - e).abs() < 1.0e-5,
            "expected {expected:?}, got {actual:?}"
        );
    }
}

pub(super) fn one_triangle_glb() -> Vec<u8> {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    glb::build_glb(json, &bin)
}

/// The minimal triangle GLB after `edit` mutates its JSON document.
pub(super) fn edited_triangle_glb(edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
    edit(&mut doc);
    glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin)
}

/// One textured triangle; `declared_mime` is metadata only, not the raster format.
pub(super) fn textured_triangle_glb(raster: &[u8], declared_mime: &str) -> Vec<u8> {
    let position_start = 0usize;
    let uv_start = position_start + 36;
    let index_start = uv_start + 24;
    // glTF bufferViews start on four-byte boundaries; the two padding bytes are not a view.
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

fn two_by_two_red_png() -> Vec<u8> {
    let img = image::RgbaImage::from_raw(
        2,
        2,
        vec![
            255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
        ],
    )
    .expect("image dims");
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .expect("encode png");
    buf.into_inner()
}

/// Six-vertex textured quad over a 2x2 red PNG atlas.
pub(super) fn textured_quad_glb() -> Vec<u8> {
    let png = two_by_two_red_png();
    let png_len = png.len();

    // BIN: positions, UVs, u16 indices, PNG bytes.
    let uv_start = 72usize;
    let idx_start = uv_start + 48;
    let img_start = idx_start + 12;
    let total = img_start + png_len;

    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},
"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2,"material":0}}]}}],
"materials":[{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}],
"textures":[{{"source":0}}],
"images":[{{"bufferView":3,"mimeType":"image/png"}}],
"accessors":[{{"bufferView":0,"count":6,"type":"VEC3","componentType":5126}},
             {{"bufferView":1,"count":6,"type":"VEC2","componentType":5126}},
             {{"bufferView":2,"count":6,"type":"SCALAR","componentType":5123}}],
"bufferViews":[{{"buffer":0,"byteLength":72}},
               {{"buffer":0,"byteOffset":{uv_start},"byteLength":48}},
               {{"buffer":0,"byteOffset":{idx_start},"byteLength":12}},
               {{"buffer":0,"byteOffset":{img_start},"byteLength":{png_len}}}],
"buffers":[{{"byteLength":{total}}}]}}"#
    );

    let mut bin = Vec::with_capacity(total);
    bin.extend(std::iter::repeat_n(0u8, 72));
    for &(u, v) in &[
        (0.0f32, 0.0f32),
        (1.0, 0.0),
        (0.5, 1.0),
        (0.0, 0.0),
        (1.0, 0.0),
        (0.5, 1.0),
    ] {
        bin.extend_from_slice(&u.to_le_bytes());
        bin.extend_from_slice(&v.to_le_bytes());
    }
    for i in [0u16, 1, 2, 3, 4, 5] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    bin.extend_from_slice(&png);
    assert_eq!(bin.len(), total);

    glb::build_glb(json.as_bytes(), &bin)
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

/// Assert the GLB length and JSON chunk alone fit `budget`, so a refusal comes
/// from metadata admission rather than the byte-based part of the estimate.
pub(super) fn assert_source_estimate_fits(glb: &[u8], budget: u64) {
    let (json_chunk, _) = glb::split(glb).expect("valid GLB fixture");
    let source_estimate = u64::try_from(glb.len())
        .unwrap_or(u64::MAX)
        .saturating_add(
            u64::try_from(json_chunk.len())
                .unwrap_or(u64::MAX)
                .saturating_mul(4),
        );
    assert!(source_estimate < budget, "the byte-based estimate fits");
}

/// Two primitives share one position accessor and one u32 index accessor;
/// `corner` is the first index and the second primitive adds a base of 3 to every index.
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

/// A triangle scene with explicit normals and u32 indices, transformed by `nodes`.
pub(super) fn transformed_triangle_glb(
    nodes: serde_json::Value,
    positions: [f32; 9],
    normals: [f32; 9],
) -> Vec<u8> {
    let json = serde_json::json!({
        "asset": {"version": "2.0"},
        "scenes": [{"nodes": [0]}],
        "nodes": nodes,
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2}]}],
        "accessors": [
            {"bufferView": 0, "count": 3, "type": "VEC3", "componentType": 5126},
            {"bufferView": 1, "count": 3, "type": "VEC3", "componentType": 5126},
            {"bufferView": 2, "count": 3, "type": "SCALAR", "componentType": 5125}
        ],
        "bufferViews": [
            {"buffer": 0, "byteLength": 36},
            {"buffer": 0, "byteOffset": 36, "byteLength": 36},
            {"buffer": 0, "byteOffset": 72, "byteLength": 12}
        ],
        "buffers": [{"byteLength": 84}]
    });
    let mut bin = Vec::with_capacity(84);
    for value in positions {
        bin.extend_from_slice(&value.to_le_bytes());
    }
    for value in normals {
        bin.extend_from_slice(&value.to_le_bytes());
    }
    for index in 0u32..3 {
        bin.extend_from_slice(&index.to_le_bytes());
    }
    glb::build_glb(&serde_json::to_vec(&json).expect("JSON"), &bin)
}
