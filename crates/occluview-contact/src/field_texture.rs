//! Packing the signed contact field into an `Rgba8Unorm` texture for the GPU.
//!
//! Each texel holds the little-endian byte pattern of one `f32`, not a color.
//! A four-byte float format is not filterable beside the base-color sampler, so
//! the vertex shader reads the texels with `textureLoad` and rebuilds the value,
//! and the varying interpolates that scalar. Packed bytes must never be sampled
//! or filtered as color channels. Non-finite values and row padding hold
//! [`FIELD_FAR_SENTINEL_MM`].

/// Sentinel for an unmeasured vertex or an unused texel, in millimeters; it is
/// past every law's paint gate, so it never paints. It is not a measurement.
pub const FIELD_FAR_SENTINEL_MM: f32 = 0.5;

/// Row-major texels holding the packed signed field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldTexels {
    /// Little-endian `f32` field values, four bytes per texel.
    pub rgba: Vec<u8>,
    /// Texels per row; vertex `i` lives at `(i % width, i / width)`.
    pub width: u32,
    /// Number of rows; unused cells in the last row hold the sentinel.
    pub height: u32,
}

/// Pack signed values row-major into rows of at most `max_width` texels, one
/// little-endian `f32` per texel, and fill unused cells with
/// [`FIELD_FAR_SENTINEL_MM`]. Non-finite values are written as the sentinel.
/// `max_width` is clamped to at least one and to the value count; an empty
/// input yields a 1x1 sentinel texture.
pub fn pack_field_texels(values: &[f32], max_width: u32) -> FieldTexels {
    let count = values.len();
    if count == 0 {
        return FieldTexels {
            rgba: sentinel_rgba(1),
            width: 1,
            height: 1,
        };
    }
    let width =
        usize::try_from(max_width.clamp(1, u32::try_from(count).unwrap_or(u32::MAX))).unwrap_or(1);
    let height = count.div_ceil(width);
    let mut rgba = Vec::with_capacity(width * height * 4);
    for value in values {
        rgba.extend_from_slice(&pack_value(*value));
    }
    for _ in count..(width * height) {
        rgba.extend_from_slice(&pack_value(FIELD_FAR_SENTINEL_MM));
    }
    FieldTexels {
        rgba,
        width: u32::try_from(width).unwrap_or(u32::MAX),
        height: u32::try_from(height).unwrap_or(u32::MAX),
    }
}

fn pack_value(value: f32) -> [u8; 4] {
    let packed = if value.is_finite() {
        value
    } else {
        FIELD_FAR_SENTINEL_MM
    };
    packed.to_le_bytes()
}

fn sentinel_rgba(texels: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(texels * 4);
    for _ in 0..texels {
        rgba.extend_from_slice(&pack_value(FIELD_FAR_SENTINEL_MM));
    }
    rgba
}
