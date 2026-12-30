//! Range of PLY vertex colors: 0..255 in integers, 0..1 in floats, and the whole type in 16-bit
//! integers once a file has a 16-bit color above 255.

use super::header::ScalarType;

/// Full intensity of an integer color stored as bytes.
pub const BYTE_WHITE: i64 = 255;

/// Full intensity of a 16-bit color that uses its whole type; `None` for any other type.
#[must_use]
pub fn sixteen_bit_white(ty: ScalarType) -> Option<i64> {
    match ty {
        ScalarType::Ushort => Some(i64::from(u16::MAX)),
        ScalarType::Short => Some(i64::from(i16::MAX)),
        _ => None,
    }
}

/// Color byte of an integer channel whose full intensity is `white`; `white` is positive.
#[must_use]
pub fn from_integer(value: i64, white: i64) -> u8 {
    let scaled = (value.clamp(0, white) * BYTE_WHITE + white / 2) / white;
    u8::try_from(scaled).unwrap_or(u8::MAX)
}

/// Color byte of a finite float channel, where 1.0 is full intensity.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to 0..=255 before narrowing"
)]
pub fn from_float(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}
