//! Resolve and decode base-color textures from GLB materials.

use occluview_core::MeshTexture;

use super::error::malformed;
use super::schema;
use crate::error::FormatError;
use crate::support::texture_decode::decode_embedded_raster;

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
mod tests;
