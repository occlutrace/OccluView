//! Brush strength mapped to a per-dab rate and a layer depth in millimeters.

use super::*;

/// Per-dab smoothing rate for `strength`; at most 0.55, zero for non-positive or NaN
/// `strength`.
pub(super) fn smooth_rate(strength: f64) -> f64 {
    let strength = strength.clamp(0.0, 1.0);
    if !(strength > 0.0) {
        return 0.0;
    }
    strength * 0.55
}

/// Layer depth in millimeters for one full-dose dab of a `radius` mm brush at `strength`;
/// non-positive or NaN `radius` or `strength` gives zero and `strength` is clamped to `0..=1`.
pub(super) fn layer_depth_mm(radius: f64, strength: f64) -> f64 {
    (radius * 0.12 * strength.clamp(0.0, 1.0)).max(0.0)
}

/// Share in `0..=1` of the way to the target after `dabs` dabs at `strength`; zero for
/// non-positive or non-finite `dabs` and for non-positive or NaN `strength`.
pub(super) fn compounded_share(dabs: f64, strength: f64) -> f64 {
    if !(dabs > 0.0) || !(strength > 0.0) || !dabs.is_finite() {
        return 0.0;
    }
    if strength >= 1.0 {
        return dabs.min(1.0);
    }
    (1.0 - (1.0 - strength).powf(dabs)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compounded_share_saturates_at_full_strength_and_non_finite_input() {
        assert_eq!(compounded_share(0.5, 1.0), 0.5);
        assert_eq!(compounded_share(2.0, 1.0), 1.0);
        assert_eq!(compounded_share(0.0, 0.5), 0.0);
        assert_eq!(compounded_share(f64::NAN, 0.5), 0.0);
        assert_eq!(compounded_share(f64::INFINITY, 0.5), 0.0);
    }

    #[test]
    fn layer_depth_scales_with_radius_and_clamps_strength() {
        assert_eq!(layer_depth_mm(1.0, 1.0), 0.12);
        assert_eq!(layer_depth_mm(2.0, 1.0), 0.24);
        assert_eq!(layer_depth_mm(1.0, 2.5), 0.12);
        assert_eq!(layer_depth_mm(1.0, -1.0), 0.0);
        assert_eq!(layer_depth_mm(1.0, f64::NAN), 0.0);
    }

    #[test]
    fn smooth_rate_is_bounded_and_zero_for_nan_strength() {
        assert_eq!(smooth_rate(f64::NAN), 0.0);
        assert_eq!(smooth_rate(-1.0), 0.0);
        assert_eq!(smooth_rate(1.0), 0.55);
        assert_eq!(smooth_rate(0.0), 0.0);
        assert_eq!(smooth_rate(2.0), smooth_rate(1.0));
    }

    #[test]
    fn compounded_share_compounds_below_full_strength() {
        let share = compounded_share(2.0, 0.5);
        assert!((share - 0.75).abs() < 1e-12);
        assert_eq!(compounded_share(0.5, 2.0), 0.5);
    }
}
