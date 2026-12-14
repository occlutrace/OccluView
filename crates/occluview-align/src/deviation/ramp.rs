//! Display color table and per-value color lookup; no statistics.

use rayon::prelude::*;

use super::{DeviationMap, DeviationStats, RampMode, RampSettings, Validity, NO_DATA_COLOR};

/// Ramp stops: position as a fraction of the display scale, sRGB bytes.
pub(super) const MAGNITUDE_RAMP: [(f64, [u8; 3]); 9] = [
    (0.0, [49, 111, 216]),
    (0.12, [70, 159, 223]),
    (0.25, [88, 204, 229]),
    (0.37, [97, 220, 177]),
    (0.5, [109, 226, 108]),
    (0.62, [188, 229, 99]),
    (0.75, [233, 205, 91]),
    (0.87, [226, 139, 70]),
    (1.0, [222, 77, 57]),
];

/// One sRGB RGBA color per entry of `map.signed_mm`; entries that are not
/// [`Validity::Measured`] or not finite use `NO_DATA_COLOR`. Color is display-only.
#[must_use]
pub fn deviation_colors(map: &DeviationMap, ramp: &RampSettings) -> Vec<[u8; 4]> {
    map.signed_mm
        .par_iter()
        .zip(map.validity.par_iter())
        .map(|(value, state)| {
            // Non-finite measured values are no data; paint them gray.
            if *state == Validity::Measured && value.is_finite() {
                ramp_color(f64::from(*value), ramp)
            } else {
                NO_DATA_COLOR
            }
        })
        .collect()
}

/// Display sRGB color for one deviation value in millimeters.
///
/// Tolerance does not affect the mapping. A non-finite value maps to a table end:
/// magnitude mode reads hot, signed mode reads the end for the sign bit of
/// `value_mm`. `bands` quantizes the position and `mode` selects magnitude or signed.
#[must_use]
pub fn ramp_color(value_mm: f64, ramp: &RampSettings) -> [u8; 4] {
    let magnitude = value_mm.abs();
    let fraction = if !value_mm.is_finite() {
        1.0
    } else if ramp.scale_mm.is_finite() && ramp.scale_mm > 0.0 {
        let low = ramp.min_mm.max(0.0).min(ramp.scale_mm);
        ((magnitude - low) / (ramp.scale_mm - low).max(f64::EPSILON)).clamp(0.0, 1.0)
    } else if magnitude == 0.0 {
        // Zero range: exact zero maps to the cool stop; any nonzero magnitude maps to the hot stop.
        0.0
    } else {
        1.0
    };
    let mut position = fraction;
    if let Some(bands) = ramp.bands.filter(|count| *count > 0) {
        let quantum = f64::from(bands);
        position = ((position * quantum).floor() / quantum).clamp(0.0, 1.0);
    }
    let position = match ramp.mode {
        RampMode::Magnitude => position,
        // Signed spans the table with zero at the green center.
        RampMode::Signed => f64::midpoint(position.copysign(value_mm), 1.0),
    };
    let [red, green, blue] = sample_ramp(&MAGNITUDE_RAMP, position);
    [red, green, blue, 255]
}

/// Piecewise-linear sRGB lookup in the stop table; a position outside `0..=1` reads the end stops.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn sample_ramp(stops: &[(f64, [u8; 3])], position: f64) -> [u8; 3] {
    let mut low = stops[0];
    for stop in stops.iter().copied() {
        if position >= stop.0 {
            low = stop;
        }
    }
    let Some(high) = stops.iter().copied().find(|stop| stop.0 > low.0) else {
        return low.1;
    };
    let span = high.0 - low.0;
    let blend = if span.abs() <= f64::EPSILON {
        0.0
    } else {
        ((position - low.0) / span).clamp(0.0, 1.0)
    };
    let mut out = [0u8; 3];
    for (slot, channel) in out.iter_mut().enumerate() {
        let start = f64::from(low.1[slot]);
        let end = f64::from(high.1[slot]);
        *channel = (start + (end - start) * blend).round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// Display scale from the summary p95, rounded up to a listed step.
///
/// The scale is at least 0.01 mm; above the last listed step it rounds up to a whole
/// millimeter. Without a summary, or with a non-finite p95, it returns 0.01 mm.
#[must_use]
pub fn suggested_scale_mm(stats: &DeviationStats) -> f64 {
    const FLOOR_MM: f64 = 0.01;
    const STEPS: [f64; 17] = [
        0.01, 0.02, 0.03, 0.05, 0.075, 0.1, 0.15, 0.2, 0.3, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 5.0,
        10.0,
    ];

    let Some(summary) = stats.summary.filter(|summary| summary.p95.is_finite()) else {
        return FLOOR_MM;
    };
    let wanted = summary.p95.max(FLOOR_MM);
    STEPS
        .into_iter()
        .find(|step| *step >= wanted)
        .unwrap_or_else(|| wanted.ceil())
}
