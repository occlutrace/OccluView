//! Scale-bar math for rendered mesh views.

use crate::app_settings::UnitDisplay;
use crate::i18n::catalog::NumberFormat;

/// Chosen bar length in millimeters and its rendered width at the current scale.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct ScaleBar {
    length_mm: f32,
    pub(crate) width_px: f32,
}

impl ScaleBar {
    /// Picks a bar about 120 px wide, or `None` when the width is not finite and positive.
    #[must_use]
    pub(crate) fn for_mm_per_px(mm_per_px: f32) -> Option<Self> {
        if !mm_per_px.is_finite() || mm_per_px <= 0.0 {
            return None;
        }

        let length_mm = nice_length_mm(mm_per_px * 120.0);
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
    pub(crate) fn label(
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
                let length = f64::from(self.length_mm) / 25.4;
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
        scaled *= 10.0;
    }
    while scaled.is_finite() && scaled > 0.0 && scaled < 1.0 {
        digits += 1;
        scaled *= 10.0;
    }
    digits
}

fn nice_length_mm(target_mm: f32) -> f32 {
    let magnitude = 10.0_f32.powf(target_mm.log10().floor());
    let normalized = target_mm / magnitude;
    let nice = if normalized < 1.5 {
        1.0
    } else if normalized < 3.5 {
        2.0
    } else if normalized < 7.5 {
        5.0
    } else {
        10.0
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
