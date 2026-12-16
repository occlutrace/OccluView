//! Maps a layer tint to the exact sRGB swatch bytes shown in the layers overlay.

use eframe::egui;

use crate::ui::palette::{CHANNEL_MAX_F32, RGBA_ALPHA_INDEX, RGBA_CHANNELS};

/// Swatch color for a layer tint: each channel clamps to 0..=1, rounds to a byte,
/// and is used as sRGB with no color-space transfer.
pub fn color32_from_tint(color: [f32; RGBA_CHANNELS]) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(
        unit_float_to_u8(color[0]),
        unit_float_to_u8(color[1]),
        unit_float_to_u8(color[2]),
        unit_float_to_u8(color[RGBA_ALPHA_INDEX]),
    )
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The channel is clamped to 0..=1 before rounding to a byte."
)]
fn unit_float_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * CHANNEL_MAX_F32).round() as u8
}

#[cfg(test)]
mod tests {
    use super::color32_from_tint;

    #[test]
    fn the_swatch_shows_the_number_the_renderer_receives() {
        let swatch = color32_from_tint([0.03, 0.15, 0.79, 1.0]);
        assert_eq!(
            [swatch.r(), swatch.g(), swatch.b()],
            [8, 38, 201],
            "the swatch must be the tint itself, rounded to bytes"
        );
    }

    #[test]
    fn full_and_empty_channels_survive_the_rounding() {
        let white = color32_from_tint([1.0, 1.0, 1.0, 1.0]);
        assert_eq!([white.r(), white.g(), white.b(), white.a()], [255; 4]);
        let black = color32_from_tint([0.0, 0.0, 0.0, 1.0]);
        assert_eq!([black.r(), black.g(), black.b()], [0, 0, 0]);
    }

    #[test]
    fn out_of_range_channels_clamp_before_rounding() {
        let color = color32_from_tint([-0.5, 2.0, 0.5, 1.0]);
        assert_eq!(
            [color.r(), color.g(), color.b(), color.a()],
            [0, 255, 128, 255]
        );
    }
}
