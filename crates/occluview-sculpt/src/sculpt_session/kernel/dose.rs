use super::*;

/// Per-dab share of Smooth and Relax: 0.55 of the clamped strength.
pub(super) fn smooth_rate(strength: f64) -> f64 {
    (strength.clamp(0.0, 1.0) * 0.55).min(1.0)
}

/// Millimetres of material added or removed at the brush centre per full-strength dab.
pub(super) fn layer_depth_mm(radius: f64, strength: f64) -> f64 {
    (radius * 0.12 * strength.clamp(0.0, 1.0)).max(0.0)
}

/// Share of the way to its target after `dabs` dab-equivalents.
pub(super) fn compounded_share(dabs: f64, strength: f64) -> f64 {
    if !(dabs > 0.0) || !(strength > 0.0) || !dabs.is_finite() {
        return 0.0;
    }
    if strength >= 1.0 {
        return dabs.min(1.0);
    }
    (1.0 - (1.0 - strength).powf(dabs)).clamp(0.0, 1.0)
}
