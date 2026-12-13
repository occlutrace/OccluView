use eframe::egui;

/// The swatch colour for a layer tint.
///
/// The renderer multiplies the tint into the shaded colour, so the swatch
/// shows the same number without a transfer.
pub(crate) fn color32_from_tint(color: [f32; 4]) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(
        unit_float_to_u8(color[0]),
        unit_float_to_u8(color[1]),
        unit_float_to_u8(color[2]),
        unit_float_to_u8(color[3]),
    )
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn unit_float_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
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
}
