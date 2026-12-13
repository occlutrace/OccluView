//! Packing the signed field into an `Rgba8Unorm` texture.

/// Field value for a vertex with no opposing surface, in millimetres.
pub const FIELD_FAR_SENTINEL_MM: f32 = 0.5;

/// Row-major texels holding the packed signed field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldTexels {
    /// Little-endian `f32` field values, four bytes per texel.
    pub rgba: Vec<u8>,
    /// Texels per row; vertex `i` lives at `(i % width, i / width)`.
    pub width: u32,
    /// Number of rows; the last row is padded with the sentinel.
    pub height: u32,
}

/// Pack a signed field row-major, one texel per value, padding rows with the sentinel.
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
