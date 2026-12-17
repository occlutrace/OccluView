//! Brush strength mapped to a per-dab rate and a layer depth in millimeters.

pub(super) fn smooth_rate(strength: f64) -> f64 {
    let strength = strength.clamp(0.0, 1.0);
    if !(strength > 0.0) {
        return 0.0;
    }
    strength * 0.55
}

pub(super) fn layer_depth_mm(radius: f64, strength: f64) -> f64 {
    (radius * 0.12 * strength.clamp(0.0, 1.0)).max(0.0)
}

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
mod tests;
