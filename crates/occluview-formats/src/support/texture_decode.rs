//! Bounded decoding for embedded PNG and JPEG textures.

use std::io::Cursor;

use image::GenericImageView;
use occluview_core::MeshTexture;

use crate::error::FormatError;

/// Largest accepted image edge, in pixels.
const MAX_TEXTURE_DIMENSION_PX: u32 = 8_192;
/// Maximum decoded RGBA bytes for one image.
pub(crate) const MAX_TEXTURE_RGBA_BYTES: u64 = 256 * 1024 * 1024;

const EMBEDDED_RASTER_FORMAT_POLICY: &str =
    "embedded texture format is not permitted; only PNG and JPEG are accepted";

pub(crate) fn decode_embedded_raster(
    bytes: &[u8],
    format: &'static str,
) -> Result<MeshTexture, FormatError> {
    let image_format = accepted_embedded_raster_format(bytes, format)?;
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image_format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_TEXTURE_DIMENSION_PX);
    limits.max_image_height = Some(MAX_TEXTURE_DIMENSION_PX);
    limits.max_alloc = Some(MAX_TEXTURE_RGBA_BYTES);
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|error| texture_error(format, format!("texture image decode failed: {error}")))?;
    let (width, height) = decoded.dimensions();
    validate_texture_dimensions(width, height, format)?;
    Ok(MeshTexture::new(
        width,
        height,
        decoded.to_rgba8().into_raw(),
    ))
}

fn accepted_embedded_raster_format(
    bytes: &[u8],
    container_format: &'static str,
) -> Result<image::ImageFormat, FormatError> {
    let image_format = image::guess_format(bytes).map_err(|error| {
        texture_error(
            container_format,
            format!("texture format detection failed: {error}"),
        )
    })?;
    match image_format {
        image::ImageFormat::Png | image::ImageFormat::Jpeg => Ok(image_format),
        unsupported => Err(texture_error(
            container_format,
            format!("{EMBEDDED_RASTER_FORMAT_POLICY}: {unsupported:?}"),
        )),
    }
}

fn validate_texture_dimensions(
    width: u32,
    height: u32,
    format: &'static str,
) -> Result<(), FormatError> {
    if width == 0 || height == 0 {
        return Err(texture_error(format, "texture dimensions must be non-zero"));
    }
    if width > MAX_TEXTURE_DIMENSION_PX || height > MAX_TEXTURE_DIMENSION_PX {
        return Err(texture_error(
            format,
            format!(
                "texture dimensions {width}x{height} exceed {MAX_TEXTURE_DIMENSION_PX}px limit"
            ),
        ));
    }
    let rgba_bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| texture_error(format, "texture RGBA size overflow"))?;
    if rgba_bytes > MAX_TEXTURE_RGBA_BYTES {
        return Err(texture_error(
            format,
            format!("texture RGBA size {rgba_bytes} exceeds {MAX_TEXTURE_RGBA_BYTES} byte limit"),
        ));
    }
    Ok(())
}

fn texture_error(format: &'static str, reason: impl Into<String>) -> FormatError {
    FormatError::Malformed {
        format,
        offset: 0,
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests;
