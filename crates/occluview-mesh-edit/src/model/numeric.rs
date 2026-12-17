//! Numeric helpers for mesh edit kernels.

use glam::Vec3;

/// A count as `f32`; exact through 2^24, at most one rounding through `u32::MAX`.
pub(crate) fn count_as_f32(count: usize) -> f32 {
    count
        .to_le_bytes()
        .iter()
        .rev()
        .fold(0.0_f32, |value, &byte| {
            value.mul_add(256.0, f32::from(byte))
        })
}

/// Right-handed basis `(u, v)` with unit `u` and `u x v = normal` (orthonormal for
/// a unit normal); zero normal gives NaN.
pub(crate) fn basis_from_normal(normal: Vec3) -> (Vec3, Vec3) {
    let axis = if normal.x.abs() > 0.9 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let u = axis.cross(normal).normalize();
    let v = normal.cross(u);
    (u, v)
}

/// Narrow a finite `f64` to `f32`; magnitudes above `f32::MAX` become infinity.
#[expect(
    clippy::cast_possible_truncation,
    reason = "finite f64 narrowed to f32 storage"
)]
pub(crate) fn finite_f64_to_f32(value: f64) -> f32 {
    debug_assert!(value.is_finite());
    value as f32
}

/// Narrow a caller-validated or clamped `f64` to `f32`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "callers validate or clamp the narrowed geometry value"
)]
pub(crate) fn narrow_f64_to_f32(value: f64) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests;
