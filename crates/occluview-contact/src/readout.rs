//! Formatting of contact magnitudes for display.

use occluview_i18n::NumberFormat;

/// Localized unit labels and number separators for contact readouts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactReadoutText {
    /// Label for micrometers.
    pub micrometers: String,
    /// Label for millimeters.
    pub millimeters: String,
    /// Label for inches.
    pub inches: String,
    /// Decimal and grouping separators.
    pub numbers: NumberFormat,
}

/// Format `magnitude_mm` in `unit`: whole micrometers below 0.9995 mm, two decimals at or above;
/// `Inches` uses four decimals. Non-finite reads `-- µm` or `-- in`, and negative input keeps its
/// sign unless the rounded value is zero.
#[must_use]
pub fn format_contact_value_in(
    magnitude_mm: f64,
    unit: ContactLengthUnit,
    text: &ContactReadoutText,
) -> String {
    match unit {
        ContactLengthUnit::Millimeters => {
            if !magnitude_mm.is_finite() {
                return format!("-- {}", text.micrometers);
            }
            if magnitude_mm.abs() < 0.9995 {
                let micros = (magnitude_mm * 1000.0).round();
                format!("{} {}", text.numbers.decimal(micros, 0), text.micrometers)
            } else {
                format!(
                    "{} {}",
                    text.numbers.decimal(magnitude_mm, 2),
                    text.millimeters
                )
            }
        }
        ContactLengthUnit::Inches => {
            if !magnitude_mm.is_finite() {
                return format!("-- {}", text.inches);
            }
            format!(
                "{} {}",
                text.numbers.decimal(magnitude_mm / 25.4, 4),
                text.inches
            )
        }
    }
}

/// Whether `magnitude_mm` shows as zero in `unit`, so a readout prints no sign in front of it.
#[must_use]
pub fn rounds_to_zero(magnitude_mm: f64, unit: ContactLengthUnit) -> bool {
    let scaled = match unit {
        ContactLengthUnit::Millimeters => magnitude_mm * 1000.0,
        ContactLengthUnit::Inches => magnitude_mm / 25.4 * 10_000.0,
    };
    scaled.is_finite() && scaled.abs() < 0.5
}

/// Unit for presenting contact gap and penetration readouts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactLengthUnit {
    /// Readouts in millimeters: whole micrometers below 0.9995 mm, two decimal places at or above.
    #[default]
    Millimeters,
    /// Readouts in inches to four decimal places, converted from millimeters.
    Inches,
}
