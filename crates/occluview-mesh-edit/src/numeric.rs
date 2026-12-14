//! Numeric helpers shared by the cap and hole kernels.

use glam::Vec3;

/// Convert a count to `f32` byte by byte; exact up to 2^24.
pub(crate) fn count_as_f32(count: usize) -> f32 {
    count
        .to_le_bytes()
        .iter()
        .rev()
        .fold(0.0_f32, |value, &byte| {
            value.mul_add(256.0, f32::from(byte))
        })
}

/// Right-handed orthonormal basis `(u, v)` for a unit `normal`, with `u x v` along
/// `normal`. The reference axis is `X`, or `Y` when `|normal.x| > 0.9`.
/// `normal` must be unit length and finite; a zero normal gives a NaN basis.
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
