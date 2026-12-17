//! Scale-bar math for rendered mesh views.

use crate::i18n::catalog::NumberFormat;
use crate::settings::UnitDisplay;

/// Target width of the scale bar in pixels.
const TARGET_BAR_WIDTH_PX: f32 = 120.0;
/// Millimeters per inch.
const MILLIMETERS_PER_INCH: f64 = 25.4;
/// Factor used to move between decimal places.
const DECIMAL_SCALE: f64 = 10.0;
/// Base of the decade used to normalize nice scale lengths.
const DECADE_BASE: f32 = 10.0;
/// Upper normalized limit for choosing 1 mm.
const NICE_ONE_LIMIT: f32 = 1.5;
/// Upper normalized limit for choosing 2 mm.
const NICE_TWO_LIMIT: f32 = 3.5;
/// Upper normalized limit for choosing 5 mm.
const NICE_FIVE_LIMIT: f32 = 7.5;
/// Five-millimeter nice step.
const NICE_FIVE_MM: f32 = 5.0;
/// Ten-millimeter nice step.
const NICE_TEN_MM: f32 = 10.0;

/// Chosen bar length in millimeters and its rendered width at the current scale.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ScaleBar {
    length_mm: f32,
    /// Rendered bar width in pixels at the current scale.
    pub width_px: f32,
}

impl ScaleBar {
    /// Picks a bar about 120 px wide, or `None` when the width is not finite and positive.
    #[must_use]
    pub fn for_mm_per_px(mm_per_px: f32) -> Option<Self> {
        if !mm_per_px.is_finite() || mm_per_px <= 0.0 {
            return None;
        }

        let length_mm = nice_length_mm(mm_per_px * TARGET_BAR_WIDTH_PX);
        let width_px = length_mm / mm_per_px;
        if !width_px.is_finite() || width_px <= 0.0 {
            return None;
        }

        Some(Self {
            length_mm,
            width_px,
        })
    }

    /// Format the bar length in `unit`, using `number_format` for digits and separators
    /// and the caller's localized unit suffix.
    #[must_use]
    pub fn label(
        self,
        unit: UnitDisplay,
        number_format: NumberFormat,
        unit_suffix: &str,
    ) -> String {
        match unit {
            UnitDisplay::Millimeters => {
                let length = f64::from(self.length_mm);
                let mm = number_format.decimal(length, decimal_places(length, 0));
                format!("{mm} {unit_suffix}")
            }
            UnitDisplay::Inches => {
                let length = f64::from(self.length_mm) / MILLIMETERS_PER_INCH;
                let inches = number_format.decimal(length, decimal_places(length, 2));
                format!("{inches} {unit_suffix}")
            }
        }
    }
}

fn decimal_places(length: f64, minimum: usize) -> usize {
    let mut digits = minimum;
    let mut scaled = length.abs();
    for _ in 0..minimum {
        scaled *= DECIMAL_SCALE;
    }
    while scaled.is_finite() && scaled > 0.0 && scaled < 1.0 {
        digits += 1;
        scaled *= DECIMAL_SCALE;
    }
    digits
}

fn nice_length_mm(target_mm: f32) -> f32 {
    let magnitude = DECADE_BASE.powf(target_mm.log10().floor());
    let normalized = target_mm / magnitude;
    let nice = if normalized < NICE_ONE_LIMIT {
        1.0
    } else if normalized < NICE_TWO_LIMIT {
        2.0
    } else if normalized < NICE_FIVE_LIMIT {
        NICE_FIVE_MM
    } else {
        NICE_TEN_MM
    };
    nice * magnitude
}

#[cfg(test)]
mod tests;
