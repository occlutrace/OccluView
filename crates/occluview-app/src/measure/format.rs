use crate::app_settings::UnitDisplay;
use crate::i18n::{message_id, LocaleManager};

/// `73.4°`: the angle to one decimal; non-finite reads the catalog's not-available label.
pub(crate) fn format_angle(degrees: f64, locale: &LocaleManager) -> String {
    if degrees.is_finite() {
        format!("{}°", locale.number_format().decimal(degrees, 1))
    } else {
        locale.tr(message_id!("measure-not-available"))
    }
}

/// `12.34 mm`, two decimals; non-finite reads the catalog's not-available label.
pub(crate) fn format_mm(mm: f64, locale: &LocaleManager) -> String {
    if mm.is_finite() {
        format!(
            "{} {}",
            locale.number_format().decimal(mm, 2),
            locale.tr(message_id!("unit-mm-suffix"))
        )
    } else {
        locale.tr(message_id!("measure-not-available"))
    }
}

/// A length in the operator's chosen unit; non-finite reads the catalog's not-available label.
pub(crate) fn format_length(mm: f64, unit: UnitDisplay, locale: &LocaleManager) -> String {
    match unit {
        UnitDisplay::Millimeters => format_mm(mm, locale),
        UnitDisplay::Inches => {
            if mm.is_finite() {
                format!(
                    "{} {}",
                    locale.number_format().decimal(mm / 25.4, 3),
                    locale.tr(message_id!("unit-inches-suffix"))
                )
            } else {
                locale.tr(message_id!("measure-not-available"))
            }
        }
    }
}

#[cfg(test)]
#[path = "format_tests.rs"]
mod tests;
