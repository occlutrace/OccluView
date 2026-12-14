//! Numeric helpers shared by the cap, hole and bridge-split modules.

use glam::Vec3;

/// A count as `f32`; exact through 2^24.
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

/// Narrow a finite `f64` to `f32`; callers range-check the value first.
#[expect(clippy::cast_possible_truncation)]
pub(crate) fn finite_f64_to_f32(value: f64) -> f32 {
    debug_assert!(value.is_finite());
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_converts_exactly_up_to_two_to_the_twenty_four() {
        assert_eq!(count_as_f32(0), 0.0);
        assert_eq!(count_as_f32(1 << 24), 16_777_216.0);
        assert_eq!(count_as_f32((1 << 24) + 1), 16_777_216.0);
    }

    #[test]
    fn basis_from_normal_returns_a_right_handed_orthonormal_pair() {
        for normal in [Vec3::X, -Vec3::X, Vec3::Z] {
            let (u, v) = basis_from_normal(normal);
            assert!((u.length() - 1.0).abs() < 1e-6);
            assert!((v.length() - 1.0).abs() < 1e-6);
            assert!(u.dot(v).abs() < 1e-6);
            assert!(u.dot(normal).abs() < 1e-6);
            assert!(v.dot(normal).abs() < 1e-6);
            assert!((u.cross(v) - normal).length() < 1e-6);
        }
    }
}
