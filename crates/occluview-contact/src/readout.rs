//! Formatting of contact magnitudes for display.

/// Format a magnitude in millimeters: whole micrometers below 0.9995 mm, two
/// decimals at or above; non-finite reads `-- µm` and negative input keeps its sign
/// unless the rounded value is zero.
#[must_use]
pub fn format_contact_value(magnitude_mm: f64) -> String {
    if !magnitude_mm.is_finite() {
        return "-- µm".to_owned();
    }
    if magnitude_mm.abs() < 0.9995 {
        let micros = (magnitude_mm * 1000.0).round();
        let micros = if micros == 0.0 { 0.0 } else { micros };
        format!("{micros} µm")
    } else {
        format!("{magnitude_mm:.2} mm")
    }
}

/// Format `magnitude_mm` in `unit`; `Inches` uses four decimals, non-finite reads
/// `-- µm` or `-- in`, and negative input keeps its sign unless the rounded value is zero.
#[must_use]
pub fn format_contact_value_in(magnitude_mm: f64, unit: ContactLengthUnit) -> String {
    match unit {
        ContactLengthUnit::Millimeters => format_contact_value(magnitude_mm),
        ContactLengthUnit::Inches => {
            if !magnitude_mm.is_finite() {
                return "-- in".to_owned();
            }
            let rendered = format!("{:.4} in", magnitude_mm / 25.4);
            if rendered == "-0.0000 in" {
                "0.0000 in".to_owned()
            } else {
                rendered
            }
        }
    }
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
