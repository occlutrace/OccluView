//! Range of PLY vertex colors: 0..255 in integers and 0..1 in floats. A file with a 16-bit color
//! above 255 uses the whole 16-bit type; one with a float color well above 1 is on the byte scale.

use super::header::ScalarType;

/// Full intensity of an integer color stored as bytes.
pub const BYTE_WHITE: i64 = 255;

/// A float color above this is not a rounding overshoot of 1.0: the file counts 0..255.
pub const FLOAT_BYTE_SCALE_ABOVE: f32 = 2.0;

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

/// Color byte of a finite float channel whose full intensity is `white`; `white` is positive.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "white is 1 or 255, and the value is clamped to 0..=255 before narrowing"
)]
pub fn from_float(value: f32, white: i64) -> u8 {
    ((value / white as f32).clamp(0.0, 1.0) * 255.0).round() as u8
}
