//! Numeric helpers shared by the hole-filling kernels.

use glam::Vec3;

/// A vertex count as `f32`, assembled from its big-endian bytes. Exact for
/// counts up to 2^24; larger counts lose precision.
///
/// This serves support fans, whose valence is not bounded by the rim-size
/// limit and can exceed `u16`.
pub(crate) fn count_as_f32(count: usize) -> f32 {
    count
        .to_le_bytes()
        .iter()
        .rev()
        .fold(0.0_f32, |value, &byte| {
            value.mul_add(256.0, f32::from(byte))
        })
}

/// Right-handed orthonormal tangent basis for a unit `normal`.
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
