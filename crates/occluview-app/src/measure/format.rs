use crate::app_settings::UnitDisplay;
use crate::i18n::catalog::NumberFormat;

/// `73.4°`: the angle to one decimal; non-finite reads `n/a`.
pub(crate) fn format_angle(degrees: f64, number_format: NumberFormat) -> String {
    if degrees.is_finite() {
        format!("{}°", number_format.decimal(degrees, 1))
    } else {
        "n/a".to_string()
    }
}

/// `12.34 mm`, two decimals; non-finite reads `n/a`.
pub(crate) fn format_mm(mm: f64, number_format: NumberFormat) -> String {
    if mm.is_finite() {
        format!("{} mm", number_format.decimal(mm, 2))
    } else {
        "n/a".to_string()
    }
}

/// A length in the operator's chosen unit; non-finite reads `n/a`.
pub(crate) fn format_length(
    mm: f64,
    unit: UnitDisplay,
    number_format: NumberFormat,
) -> String {
    match unit {
        UnitDisplay::Millimeters => format_mm(mm, number_format),
        UnitDisplay::Inches => {
            if mm.is_finite() {
                format!("{} in", number_format.decimal(mm / 25.4, 3))
            } else {
                "n/a".to_string()
            }
        }
    }
}

#[cfg(test)]
#[path = "format_tests.rs"]
mod tests;
