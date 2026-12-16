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
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::float_cmp,
        reason = "Scale bar tests compare exact lengths and unwrap fixed valid fixtures."
    )]
    use super::*;

    #[test]
    fn a_closer_view_puts_fewer_millimetres_in_the_bar() {
        let wide = ScaleBar::for_mm_per_px(80.0 / 512.0).expect("a wide view");
        let close = ScaleBar::for_mm_per_px(8.0 / 512.0).expect("the same view, zoomed in");
        assert!(
            close.length_mm < wide.length_mm,
            "zooming in by ten did not shorten the bar: {} then {}",
            wide.length_mm,
            close.length_mm
        );
        for bar in [wide, close] {
            assert!(
                bar.width_px > 0.0 && bar.width_px.is_finite(),
                "a bar has to be drawable: {bar:?}"
            );
        }
    }

    #[test]
    fn picks_readable_bar_for_typical_arch_width() {
        let bar = ScaleBar::for_mm_per_px(80.0 / 512.0).unwrap();

        assert_eq!(bar.length_mm, 20.0);
        assert!((bar.width_px - 128.0).abs() < 0.01);
        assert_eq!(
            bar.label(UnitDisplay::Millimeters, NumberFormat::for_tag("en"), "mm"),
            "20 mm"
        );
        assert_eq!(
            bar.label(UnitDisplay::Inches, NumberFormat::for_tag("en"), "in"),
            "0.79 in"
        );
    }

    #[test]
    fn returns_none_for_invalid_dimensions() {
        assert!(ScaleBar::for_mm_per_px(0.0).is_none());
        assert!(ScaleBar::for_mm_per_px(-1.0).is_none());
        assert!(ScaleBar::for_mm_per_px(f32::NEG_INFINITY).is_none());
        assert!(ScaleBar::for_mm_per_px(f32::INFINITY).is_none());
        assert!(ScaleBar::for_mm_per_px(f32::NAN).is_none());
    }

    #[test]
    fn keeps_small_scenes_in_millimeters() {
        let bar = ScaleBar::for_mm_per_px(4.0 / 512.0).unwrap();

        assert_eq!(bar.length_mm, 1.0);
        assert!((bar.width_px - 128.0).abs() < 0.01);
        assert_eq!(
            bar.label(UnitDisplay::Millimeters, NumberFormat::for_tag("en"), "mm"),
            "1 mm"
        );
    }

    #[test]
    fn zoomed_scale_bar_keeps_nonzero_lengths_in_both_units_and_locales() {
        let bar = ScaleBar::for_mm_per_px(0.5 / 512.0).expect("close view");
        assert_eq!(bar.length_mm, 0.1);
        for (tag, mm_suffix, inch_suffix, mm, inches) in [
            ("en", "mm", "in", "0.1 mm", "0.004 in"),
            ("de", "mm", "in", "0,1 mm", "0,004 in"),
            ("ru", "мм", "дюйм", "0,1 мм", "0,004 дюйм"),
        ] {
            assert_eq!(
                bar.label(
                    UnitDisplay::Millimeters,
                    NumberFormat::for_tag(tag),
                    mm_suffix
                ),
                mm
            );
            assert_eq!(
                bar.label(UnitDisplay::Inches, NumberFormat::for_tag(tag), inch_suffix),
                inches
            );
        }
    }

    #[test]
    fn rounds_large_scenes_to_nice_lengths() {
        let bar = ScaleBar::for_mm_per_px(500.0 / 512.0).unwrap();

        assert_eq!(bar.length_mm, 100.0);
        assert!((bar.width_px - 102.4).abs() < 0.01);
        assert_eq!(
            bar.label(UnitDisplay::Millimeters, NumberFormat::for_tag("en"), "mm"),
            "100 mm"
        );
    }
}
