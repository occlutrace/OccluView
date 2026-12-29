//! Shared presentation settings: viewport background, units, ruler angle, theme
//! preference, and scroll behavior.

use serde::{Deserialize, Serialize};

use crate::i18n::{MessageId, message_id};

/// Number of RGBA channels in a linear viewport background color.
const LINEAR_RGBA_CHANNELS: usize = 4;

/// Gray viewport background color.
const VIEWPORT_GRAY_COLOR: egui::Color32 = egui::Color32::from_rgb(226, 230, 234);
/// White viewport background color.
const VIEWPORT_WHITE_COLOR: egui::Color32 = egui::Color32::from_rgb(247, 247, 247);
/// Dark viewport background color.
const VIEWPORT_DARK_COLOR: egui::Color32 = egui::Color32::from_rgb(32, 35, 40);
/// Maximum 8-bit sRGB channel value.
const SRGB_CHANNEL_MAX: f64 = 255.0;
/// Linear-to-sRGB threshold below which the linear segment applies.
const SRGB_LINEAR_THRESHOLD: f64 = 0.040_45;
/// Slope of the linear segment of the sRGB transfer function.
const SRGB_LINEAR_SLOPE: f64 = 12.92;
/// Offset of the gamma segment of the sRGB transfer function.
const SRGB_GAMMA_OFFSET: f64 = 0.055;
/// Scale of the gamma segment of the sRGB transfer function.
const SRGB_GAMMA_SCALE: f64 = 1.055;
/// Exponent of the gamma segment of the sRGB transfer function.
const SRGB_GAMMA_EXPONENT: f64 = 2.4;

/// Viewport background color choice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewportBackground {
    /// Neutral light gray background.
    #[default]
    Gray,
    /// White background.
    White,
    /// Dark background.
    Dark,
}

impl ViewportBackground {
    /// All viewport background choices in display order.
    pub const OPTIONS: [Self; 3] = [Self::Gray, Self::White, Self::Dark];

    /// Whether this background is dark.
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    /// sRGB color of this background.
    pub const fn srgb(self) -> egui::Color32 {
        match self {
            Self::Gray => VIEWPORT_GRAY_COLOR,
            Self::White => VIEWPORT_WHITE_COLOR,
            Self::Dark => VIEWPORT_DARK_COLOR,
        }
    }

    /// Linear RGBA channels, including an opaque alpha of `1.0`.
    pub fn linear(self) -> [f64; LINEAR_RGBA_CHANNELS] {
        let color = self.srgb();
        [
            srgb_to_linear_channel(color.r()),
            srgb_to_linear_channel(color.g()),
            srgb_to_linear_channel(color.b()),
            1.0,
        ]
    }
}

fn srgb_to_linear_channel(value: u8) -> f64 {
    let c = f64::from(value) / SRGB_CHANNEL_MAX;
    if c <= SRGB_LINEAR_THRESHOLD {
        c / SRGB_LINEAR_SLOPE
    } else {
        ((c + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_GAMMA_EXPONENT)
    }
}

/// Length unit used for measurements and scale bars.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitDisplay {
    /// Millimeters.
    #[default]
    Millimeters,
    /// Inches.
    Inches,
}

impl UnitDisplay {
    /// All unit choices in display order.
    pub const OPTIONS: [Self; 2] = [Self::Millimeters, Self::Inches];

    /// Message id of the localized suffix shown beside lengths in this unit.
    pub fn suffix_message(self) -> MessageId {
        match self {
            Self::Millimeters => message_id!("unit-mm-suffix"),
            Self::Inches => message_id!("unit-inches-suffix"),
        }
    }
}

/// How a ruler line selects its angle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RulerLineAngle {
    /// Any angle.
    #[default]
    Free,
    /// Locks the line perpendicular to the surface.
    Perpendicular,
}

impl RulerLineAngle {
    /// All ruler angle choices in display order.
    pub const OPTIONS: [Self; 2] = [Self::Free, Self::Perpendicular];

    /// The other ruler angle choice.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Free => Self::Perpendicular,
            Self::Perpendicular => Self::Free,
        }
    }
}

/// Light or dark chrome theme preference.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreference {
    /// Light theme.
    #[default]
    Light,
    /// Dark theme.
    Dark,
}

impl ThemePreference {
    /// All theme choices in display order.
    pub const OPTIONS: [Self; 2] = [Self::Light, Self::Dark];
}

/// Action performed by the two-finger scroll gesture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScrollBehavior {
    /// Two-finger scroll pans.
    #[default]
    Pan,
    /// Two-finger scroll zooms.
    Zoom,
}

impl ScrollBehavior {
    /// All scroll behavior choices in display order.
    #[cfg(target_os = "macos")]
    pub const OPTIONS: [Self; 2] = [Self::Pan, Self::Zoom];
}
