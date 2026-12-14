//! Formatting of contact magnitudes for display.

/// Format a magnitude in millimeters: below 0.9995 mm as whole micrometers, at or above as two decimal places of millimeters.
/// Magnitudes are non-negative; a non-finite value reads `-- µm` and a negative finite value keeps its sign.
pub fn format_contact_value(magnitude_mm: f64) -> String {
    if !magnitude_mm.is_finite() {
        return "-- µm".to_owned();
    }
    if magnitude_mm < 0.9995 {
        format!("{} µm", (magnitude_mm * 1000.0).round())
    } else {
        format!("{magnitude_mm:.2} mm")
    }
}

/// Format `magnitude_mm` in `unit`. `Millimeters` uses [`format_contact_value`]; `Inches` divides by 25.4 and uses four decimal places.
/// Magnitudes are non-negative; a non-finite value reads `-- µm` or `-- in`, and a negative finite value keeps its sign.
#[must_use]
pub fn format_contact_value_in(magnitude_mm: f64, unit: ContactLengthUnit) -> String {
    match unit {
        ContactLengthUnit::Millimeters => format_contact_value(magnitude_mm),
        ContactLengthUnit::Inches => {
            if !magnitude_mm.is_finite() {
                return "-- in".to_owned();
            }
            format!("{:.4} in", magnitude_mm / 25.4)
        }
    }
}

/// Unit used to present contact gap and penetration readouts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactLengthUnit {
    /// Readouts in millimeters: whole micrometers below 0.9995 mm, two decimal places at or above.
    #[default]
    Millimeters,
    /// Readouts in inches to four decimal places, converted from millimeters.
    Inches,
}
