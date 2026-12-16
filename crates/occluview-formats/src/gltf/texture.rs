//! Resolve and decode base-color textures from GLB materials.

use occluview_core::MeshTexture;

use super::error::malformed;
use super::schema;
use crate::error::FormatError;
use crate::texture_decode::decode_embedded_raster;

/// Decode a material's base-color texture from the GLB binary chunk, or `None`.
/// A non-default color factor, alternate UVs or texture extensions, or an image
/// without a `bufferView` are errors; the PNG/JPEG signature decides, not the mimeType.
pub(super) fn resolve_material_texture(
    doc: &schema::Document,
    material_idx: usize,
    bin_chunk: &[u8],
) -> Result<Option<MeshTexture>, FormatError> {
    let Some(base_color_tex) = material_base_color_texture(doc, material_idx)? else {
        return Ok(None);
    };
    let tex_idx = base_color_tex
        .get("index")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| malformed("baseColorTexture has no index"))?;
    let tex_idx = usize::try_from(tex_idx).map_err(|_| malformed("texture index out of range"))?;
    let img_bytes = embedded_image_bytes(doc, tex_idx, bin_chunk)?;
    decode_embedded_raster(img_bytes, "glTF").map(Some)
}

fn material_base_color_texture(
    doc: &schema::Document,
    material_idx: usize,
) -> Result<Option<&serde_json::Value>, FormatError> {
    let material = doc
        .materials
        .get(material_idx)
        .ok_or_else(|| malformed("material out of range"))?;
    if !material.is_object() {
        return Err(malformed("material must be a JSON object"));
    }
    let Some(pbr) = material.get("pbrMetallicRoughness") else {
        return Ok(None);
    };
    if !pbr.is_object() {
        return Err(malformed("pbrMetallicRoughness must be a JSON object"));
    }
    if pbr.get("baseColorFactor").is_some_and(|factor| {
        factor.as_array().is_none_or(|values| {
            values.len() != 4 || values.iter().any(|value| value.as_f64() != Some(1.0))
        })
    }) {
        return Err(malformed(
            "non-default baseColorFactor is unsupported; material color cannot be discarded",
        ));
    }
    let Some(base_color_tex) = pbr.get("baseColorTexture") else {
        return Ok(None);
    };
    if base_color_tex
        .get("texCoord")
        .is_some_and(|value| value.as_u64() != Some(0))
        || base_color_tex.get("extensions").is_some_and(|value| {
            value
                .as_object()
                .is_none_or(|extensions| !extensions.is_empty())
        })
    {
        return Err(malformed(
            "alternate or transformed base-color coordinates are unsupported",
        ));
    }
    Ok(Some(base_color_tex))
}

fn embedded_image_bytes<'a>(
    doc: &schema::Document,
    tex_idx: usize,
    bin_chunk: &'a [u8],
) -> Result<&'a [u8], FormatError> {
    let texture = doc
        .textures
        .get(tex_idx)
        .ok_or_else(|| malformed("texture out of range"))?;
    let source = texture
        .source
        .ok_or_else(|| malformed("texture has no source"))?;
    let image = doc
        .images
        .get(source)
        .ok_or_else(|| malformed("image out of range"))?;
    let bv_idx = image
        .buffer_view
        .ok_or_else(|| malformed("image has no bufferView (external URI unsupported)"))?;
    let bv = doc
        .buffer_views
        .get(bv_idx)
        .ok_or_else(|| malformed("image bufferView out of range"))?;
    let buffer = doc
        .buffers
        .get(bv.buffer)
        .ok_or_else(|| malformed("image buffer out of range"))?;
    if bv.buffer != 0 || buffer.uri.is_some() {
        return Err(malformed(
            "external image buffers are unsupported (GLB only)",
        ));
    }
    let offset = bv.byte_offset.unwrap_or(0);
    let end = offset
        .checked_add(bv.byte_length as usize)
        .ok_or_else(|| malformed("image bufferView byte range overflows"))?;
    if end > buffer.byte_length as usize {
        return Err(malformed(
            "image bufferView extends past its declared buffer",
        ));
    }
    let img_bytes = bin_chunk.get(offset..end).ok_or(FormatError::Truncated {
        format: "glTF",
        expected: end,
        got: bin_chunk.len(),
    })?;
    Ok(img_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image_document() -> (schema::Document, Vec<u8>) {
        let png = crate::glb_writer::encode_png(&MeshTexture::new(1, 1, vec![255, 0, 0, 255]))
            .expect("PNG");
        let doc = serde_json::from_value(serde_json::json!({
            "asset": {"version": "2.0"},
            "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "textures": [{"source": 0}],
            "images": [{"bufferView": 0, "mimeType": "image/png"}],
            "bufferViews": [{"buffer": 0, "byteLength": png.len()}],
            "buffers": [{"byteLength": png.len()}]
        }))
        .expect("document");
        (doc, png)
    }

    #[test]
    fn image_view_rejects_offset_overflow() {
        let (mut doc, png) = image_document();
        doc.buffer_views[0].byte_offset = Some(usize::MAX);
        doc.buffer_views[0].byte_length = 1;
        let error = resolve_material_texture(&doc, 0, &png)
            .expect_err("offset plus length must not overflow");
        assert!(format!("{error}").contains("overflows"), "{error}");
    }

    #[test]
    fn image_view_rejects_the_wrong_buffer() {
        let (mut doc, png) = image_document();
        doc.buffer_views[0].buffer = 1;
        let error = resolve_material_texture(&doc, 0, &png).expect_err("only buffer 0 exists");
        assert!(
            format!("{error}").contains("image buffer out of range"),
            "{error}"
        );
    }

    #[test]
    fn an_image_buffer_other_than_the_bin_chunk_is_refused() {
        let (mut doc, png) = image_document();
        doc.buffers.push(schema::Buffer {
            uri: None,
            byte_length: u32::try_from(png.len()).expect("fixture size"),
        });
        doc.buffer_views[0].buffer = 1;
        let Err(error) = resolve_material_texture(&doc, 0, &png) else {
            panic!("only the BIN chunk may carry image bytes");
        };
        assert!(
            format!("{error}").contains("GLB only"),
            "the refusal must name the GLB-only policy: {error}"
        );
    }

    #[test]
    fn image_view_cannot_read_past_its_declared_buffer() {
        let (mut doc, png) = image_document();
        doc.buffers[0].byte_length = 1;
        let error =
            resolve_material_texture(&doc, 0, &png).expect_err("the view must fit its buffer");
        assert!(
            format!("{error}").contains("extends past its declared buffer"),
            "{error}"
        );
    }

    #[test]
    fn external_image_references_are_refused() {
        let (mut doc, png) = image_document();
        doc.images[0].buffer_view = None;
        doc.images[0].uri = Some("atlas.png".to_string());
        let Err(error) = resolve_material_texture(&doc, 0, &png) else {
            panic!("an image with only a uri must be refused");
        };
        assert!(format!("{error}").contains("external URI"));

        let (mut doc, png) = image_document();
        doc.buffers[0].uri = Some("scan.bin".to_string());
        let Err(error) = resolve_material_texture(&doc, 0, &png) else {
            panic!("a buffer with a uri must be refused");
        };
        assert!(format!("{error}").contains("GLB only"));
    }

    #[test]
    fn image_view_reads_a_valid_embedded_image() {
        let (doc, png) = image_document();
        let texture = resolve_material_texture(&doc, 0, &png)
            .expect("valid view")
            .expect("image");
        assert_eq!(texture.rgba, [255, 0, 0, 255]);
    }

    #[test]
    fn non_object_material_and_pbr_are_refused() {
        let (mut doc, png) = image_document();
        doc.materials = vec![serde_json::json!(42)];
        let error = resolve_material_texture(&doc, 0, &png)
            .expect_err("a material record must be a JSON object");
        assert!(matches!(&error, FormatError::Malformed { .. }), "{error}");
        assert!(
            format!("{error}").contains("material must be a JSON object"),
            "{error}"
        );

        let (mut doc, png) = image_document();
        doc.materials = vec![serde_json::json!({"pbrMetallicRoughness": 7})];
        let error = resolve_material_texture(&doc, 0, &png)
            .expect_err("pbrMetallicRoughness must be a JSON object");
        assert!(
            format!("{error}").contains("pbrMetallicRoughness must be a JSON object"),
            "{error}"
        );
    }

    #[test]
    fn image_view_cannot_read_past_the_bin_chunk() {
        let (doc, png) = image_document();
        let short = &png[..png.len() - 1];
        let error = resolve_material_texture(&doc, 0, short)
            .expect_err("a BIN chunk shorter than the declared view is truncated");
        match &error {
            FormatError::Truncated {
                format,
                expected,
                got,
            } => {
                assert_eq!(*format, "glTF");
                assert_eq!(*expected, png.len());
                assert_eq!(*got, png.len() - 1);
            }
            other => panic!("expected a truncated glTF error, got {other:?}"),
        }
    }

    #[test]
    fn material_reference_out_of_range_is_refused() {
        let (doc, png) = image_document();
        let error =
            resolve_material_texture(&doc, 1, &png).expect_err("material index 1 does not exist");
        assert!(
            format!("{error}").contains("material out of range"),
            "{error}"
        );
    }

    #[test]
    fn missing_texture_references_are_refused() {
        let (mut doc, png) = image_document();
        doc.textures.clear();
        let error = resolve_material_texture(&doc, 0, &png)
            .expect_err("base color texture index 0 has no texture");
        assert!(
            format!("{error}").contains("texture out of range"),
            "{error}"
        );

        let (mut doc, png) = image_document();
        doc.textures[0].source = None;
        let error =
            resolve_material_texture(&doc, 0, &png).expect_err("texture has no source image");
        assert!(
            format!("{error}").contains("texture has no source"),
            "{error}"
        );

        let (mut doc, png) = image_document();
        doc.textures[0].source = Some(1);
        let error =
            resolve_material_texture(&doc, 0, &png).expect_err("image index 1 does not exist");
        assert!(format!("{error}").contains("image out of range"), "{error}");

        let (mut doc, png) = image_document();
        doc.materials = vec![serde_json::json!({"pbrMetallicRoughness":{"baseColorTexture":{}}})];
        let error = resolve_material_texture(&doc, 0, &png)
            .expect_err("baseColorTexture without index is malformed");
        assert!(
            format!("{error}").contains("baseColorTexture has no index"),
            "{error}"
        );
    }
}
