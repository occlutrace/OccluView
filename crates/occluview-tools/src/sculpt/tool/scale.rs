//! Affine scale helpers: mean axis length for display and strict uniform-scale validation.

use glam::Affine3A;

/// Number of transform axes averaged for a uniform scale.
const AXIS_COUNT: f32 = 3.0;

/// Mean of the three axis lengths, or 1.0 when non-finite or at most `f32::EPSILON`.
pub fn mean_uniform_scale(transform: &Affine3A) -> f32 {
    let m = transform.matrix3;
    let mean = (m.x_axis.length() + m.y_axis.length() + m.z_axis.length()) / AXIS_COUNT;
    if mean.is_finite() && mean > f32::EPSILON {
        mean
    } else {
        1.0
    }
}

/// Uniform positive scale of equal-length orthogonal axes, or `None` for a mirrored,
/// sheared, non-uniform or non-finite transform.
pub fn uniform_scale_factor(transform: &Affine3A) -> Option<f32> {
    /// Relative tolerance for comparing the three axis scales.
    const RELATIVE_TOLERANCE: f32 = 1.0e-4;
    let m = transform.matrix3;
    let axes = [m.x_axis, m.y_axis, m.z_axis];
    let lengths = axes.map(glam::Vec3A::length);
    let max = lengths.iter().copied().fold(0.0_f32, f32::max);
    let min = lengths.iter().copied().fold(f32::INFINITY, f32::min);
    if !max.is_finite()
        || max <= f32::EPSILON
        || !min.is_finite()
        || !transform.translation.is_finite()
        || !transform.inverse().is_finite()
        || (max - min) > max * RELATIVE_TOLERANCE
        || !m.determinant().is_finite()
        || m.determinant() <= 0.0
    {
        return None;
    }
    for (index, axis) in axes.iter().enumerate() {
        for other in axes.iter().skip(index + 1) {
            if axis.dot(*other).abs() > max * max * RELATIVE_TOLERANCE {
                return None;
            }
        }
    }
    Some((lengths[0] + lengths[1] + lengths[2]) / AXIS_COUNT)
}

#[cfg(test)]
mod tests;
