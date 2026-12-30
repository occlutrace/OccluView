//! Numeric helpers for mesh edit kernels.

use glam::{DVec3, Vec3};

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
    // Chosen on the direction, so a short normal along X does not pick X.
    let axis = if normal.normalize().x.abs() > 0.9 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let u = axis.cross(normal).normalize();
    let v = normal.cross(u);
    (u, v)
}

/// Projects a closed point ring onto its centroid Newell plane as `f32` pairs;
/// `None` when the normal is non-finite or at or below `scale^4 * f64::EPSILON`
/// and `fallback` is `None`.
pub(crate) fn project_ring_to_plane(
    points: &[DVec3],
    fallback: Option<Vec3>,
) -> Option<Vec<[f32; 2]>> {
    let count = points.len();
    let mut centroid = DVec3::ZERO;
    for &point in points {
        centroid += point;
    }
    centroid /= f64::from(count_as_f32(count.max(1)));

    // Newell normal about the centroid avoids far-origin cancellation.
    let mut normal = DVec3::ZERO;
    let mut scale = 0.0_f64;
    for index in 0..count {
        let current = points[index] - centroid;
        scale = scale.max(current.abs().max_element());
        let next = points[(index + 1) % count] - centroid;
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    let normal_limit = scale * scale * scale * scale * f64::EPSILON;
    let normal = if normal.is_finite() && normal.length_squared() > normal_limit {
        normal.normalize().as_vec3()
    } else {
        fallback?
    };
    let (tangent_u, tangent_v) = basis_from_normal(normal);
    let (tangent_u, tangent_v) = (tangent_u.as_dvec3(), tangent_v.as_dvec3());
    Some(
        points
            .iter()
            .map(|point| {
                let relative = *point - centroid;
                [
                    narrow_f64_to_f32(relative.dot(tangent_u)),
                    narrow_f64_to_f32(relative.dot(tangent_v)),
                ]
            })
            .collect(),
    )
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
