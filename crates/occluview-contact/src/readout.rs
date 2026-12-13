//! Formatting of contact magnitudes for display. Callers pass a non-negative
//! magnitude in millimeters; a non-finite value reads as the unit's placeholder.

/// Format a non-negative magnitude, in millimeters: whole micrometers below
/// 0.9995 mm, two decimals at or above, and `-- µm` when not finite. A negative
/// input keeps its sign; callers pass the magnitude of a signed reading.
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

/// Format `magnitude_mm` in `unit`: millimeters follow [`format_contact_value`],
/// inches keep four decimals, and a non-finite value reads the unit's
/// placeholder (`-- µm` or `-- in`).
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
    /// Readouts in millimeters, switching to micrometers below 0.9995 mm.
    #[default]
    Millimeters,
    /// Readouts in inches, converted from millimeters.
    Inches,
}
