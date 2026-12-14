//! Narrowing casts shared by the field, hover, law, and statistics modules.

/// A count narrowed to `u32`, saturating at `u32::MAX`.
pub(crate) fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// A value narrowed to `f32`; out-of-range magnitudes become infinite.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn to_f32(value: f64) -> f32 {
    value as f32
}
