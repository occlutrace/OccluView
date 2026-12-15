use glam::Affine3A;

/// Mean of the three axis lengths, or 1.0 if that mean is non-finite or at most `f32::EPSILON`.
pub(crate) fn mean_uniform_scale(transform: &Affine3A) -> f32 {
    let m = transform.matrix3;
    let mean = (m.x_axis.length() + m.y_axis.length() + m.z_axis.length()) / 3.0;
    if mean.is_finite() && mean > f32::EPSILON {
        mean
    } else {
        1.0
    }
}

/// Uniform positive scale for three orthogonal axes of equal length within a
/// relative tolerance and longer than `f32::EPSILON`; `None` for a mirrored,
/// sheared, non-uniform or non-finite transform.
pub(crate) fn uniform_scale_factor(transform: &Affine3A) -> Option<f32> {
    const RELATIVE_TOLERANCE: f32 = 1.0e-4;
    let m = transform.matrix3;
    let axes = [m.x_axis, m.y_axis, m.z_axis];
    let lengths = axes.map(glam::Vec3A::length);
    let max = lengths.iter().copied().fold(0.0_f32, f32::max);
    let min = lengths.iter().copied().fold(f32::INFINITY, f32::min);
    if !max.is_finite()
        || max <= f32::EPSILON
        || !min.is_finite()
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
    Some((lengths[0] + lengths[1] + lengths[2]) / 3.0)
}

#[cfg(test)]
#[path = "scale_tests.rs"]
mod scale_tests;
