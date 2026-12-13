//! Packing the signed field into a GPU texture.
//!
//! The renderer loads the field in its vertex stage, so it travels as an
//! `Rgba8Unorm` texture rather than a vertex attribute: the core vertex format
//! is a fixed 36 bytes shared by every layer. Every adapter can filter this
//! format, and filtering is what smooths the interpolated field.
//!
//! Byte 0 of a texel is the least significant byte of the little-endian `f32`,
//! so the shader decodes with a shift, an or and a `bitcast`.

/// What a vertex with no opposing surface is packed as, in millimetres.
///
/// Not infinity, because `0 * inf` in an interpolated varying poisons a whole
/// triangle, and not zero, which is exact touch and fully painted. A finite
/// value past every law's paint edge and feather, and inside the search radius,
/// so a hover read-back sees an unpainted distance.
pub const FIELD_FAR_SENTINEL_MM: f32 = 0.5;

/// One packed field, ready to become an `Rgba8Unorm` texture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldTexels {
    /// `width * height * 4` bytes: one texel per field value, then padding.
    pub rgba: Vec<u8>,
    /// Texels per row. Also the row stride the vertex stage decodes with:
    /// vertex `i` lives at `(i % width, i / width)`.
    pub width: u32,
    /// Rows in the texture.
    pub height: u32,
}

/// Pack a signed field, one texel per vertex value, row-major.
///
/// `max_width` is the caller's device limit or preferred row length, clamped to
/// at least 1 and narrowed to the value count. Rows are padded with
/// [`FIELD_FAR_SENTINEL_MM`] so a texel read past the end cannot paint. An
/// empty field packs as one sentinel texel.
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

/// One texel: the little-endian bytes of the value, or of the sentinel when
/// there is no measurement to pack.
fn pack_value(value: f32) -> [u8; 4] {
    let packed = if value.is_finite() {
        value
    } else {
        FIELD_FAR_SENTINEL_MM
    };
    packed.to_le_bytes()
}

/// The four bytes of the sentinel, for a texture that carries no field at all.
fn sentinel_rgba(texels: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(texels * 4);
    for _ in 0..texels {
        rgba.extend_from_slice(&pack_value(FIELD_FAR_SENTINEL_MM));
    }
    rgba
}
