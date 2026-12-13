/// µm below 0.9995 mm, mm at or above; non-finite input reads `-- µm`.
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

/// Format `magnitude_mm` in `unit`; inches keep four decimals and non-finite input reads `-- in`.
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
    /// Readouts in millimeters, switching to µm below 1 mm.
    #[default]
    Millimeters,
    /// Readouts in inches, converted from millimeters.
    Inches,
}
