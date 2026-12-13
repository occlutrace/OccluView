/// A distance from touch in millimetres, spelled in micrometres below 0.9995 mm
/// and in millimetres at or above it. Non-finite input returns `-- µm`.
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

/// The same reading in the operator's chosen length unit: micrometres or
/// millimetres, or inches with four decimals.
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

/// Which length unit a contact reading is shown in.
///
/// The app maps its `UnitDisplay` preference onto this.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactLengthUnit {
    /// Millimetres (or micrometres for a sub-millimetre gap).
    #[default]
    Millimeters,
    /// Inches.
    Inches,
}
