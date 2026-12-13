/// Distance from touch in millimetres, spelled in µm below 0.9995 and in mm at
/// or above it. Non-finite input returns `-- µm`.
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

/// Same reading in the operator's unit: µm or mm, or inches with four decimals.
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

/// Length unit for a contact reading; the app maps its `UnitDisplay` here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactLengthUnit {
    #[default]
    Millimeters,
    Inches,
}
