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
mod tests {
    use super::*;

    #[test]
    fn count_converts_exactly_up_to_two_to_the_twenty_four() {
        assert_eq!(count_as_f32(0), 0.0);
        assert_eq!(count_as_f32((1 << 24) - 1), 16_777_215.0);
        assert_eq!(count_as_f32(1 << 24), 16_777_216.0);
        assert_eq!(count_as_f32((1 << 24) + 1), 16_777_216.0);
    }

    #[test]
    fn count_conversion_matches_the_f32_cast_through_u32_max() {
        for count in [
            0_usize,
            1,
            255,
            256,
            65_535,
            (1 << 24) - 1,
            1 << 24,
            (1 << 24) + 1,
            (1 << 24) + 3,
            u32::MAX as usize,
        ] {
            assert_eq!(count_as_f32(count), count as f32);
        }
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

    #[test]
    fn basis_from_normal_returns_a_nan_basis_for_a_zero_normal() {
        let (u, v) = basis_from_normal(Vec3::ZERO);
        assert!(u.to_array().iter().all(|value| value.is_nan()));
        assert!(v.to_array().iter().all(|value| value.is_nan()));
    }

    #[test]
    fn finite_f64_to_f32_narrows_and_overflows_above_f32_range() {
        assert_eq!(finite_f64_to_f32(0.5), 0.5);
        assert_eq!(finite_f64_to_f32(f64::from(f32::MAX)), f32::MAX);
        assert_eq!(finite_f64_to_f32(1.0e300), f32::INFINITY);
    }
}
