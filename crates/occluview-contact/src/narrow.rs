//! Numeric narrowing helpers with saturating integer conversion and IEEE float narrowing.

/// Narrow a count to `u32`, saturating at `u32::MAX`.
pub(crate) fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// Narrow `f64` to `f32`; finite values out of range become infinite or zero, NaN stays NaN.
#[allow(
    clippy::cast_possible_truncation,
    reason = "this is the explicit narrowing conversion"
)]
pub(crate) fn to_f32(value: f64) -> f32 {
    value as f32
}
