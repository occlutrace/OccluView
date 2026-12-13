use super::*;

/// Per-dab share of Smooth and Relax: 0.55 of the clamped strength.
pub(super) fn smooth_rate(strength: f64) -> f64 {
    (strength.clamp(0.0, 1.0) * 0.55).min(1.0)
}

/// Millimetres of Deposit or Erode material at the brush centre from one
/// full-strength dab: 0.12 of the radius.
pub(super) fn layer_depth_mm(radius: f64, strength: f64) -> f64 {
    (radius * 0.12 * strength.clamp(0.0, 1.0)).max(0.0)
}

/// The share of the way to its target a vertex has travelled after `dabs`
/// dab-equivalents, each moving `strength` of the remaining way. One full dab
/// gives exactly `strength`; a fractional weight gives the matching fraction
/// of a dab. A full-strength brush keeps its falloff up to one dab.
pub(super) fn compounded_share(dabs: f64, strength: f64) -> f64 {
    if !(dabs > 0.0) || !(strength > 0.0) || !dabs.is_finite() {
        return 0.0;
    }
    if strength >= 1.0 {
        return dabs.min(1.0);
    }
    (1.0 - (1.0 - strength).powf(dabs)).clamp(0.0, 1.0)
}
