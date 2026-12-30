//! Range of OBJ vertex colors. A channel with a decimal point runs 0..1. An integer channel is a
//! byte, unless no integer channel in the file is above 1; then it is 0 or full intensity.

/// Reads color channels and remembers what their integers say about the range of the file.
#[derive(Clone, Copy, Debug, Default)]
pub struct ColorChannels {
    unit_integers: bool,
    has_one: bool,
    has_byte: bool,
}

impl ColorChannels {
    /// Color byte of one channel; `None` when `token` is not a finite number.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "both branches clamp to 0..=255 before narrowing"
    )]
    pub fn read(&mut self, token: &str) -> Option<u8> {
        if let Ok(value) = token.parse::<i32>() {
            self.has_one |= value == 1;
            self.has_byte |= value > 1;
            let white = if self.unit_integers { u8::MAX } else { 1 };
            return Some((value.clamp(0, 255) as u8).saturating_mul(white));
        }
        let value = token
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite())?;
        Some((value.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    /// Channels to read the file again with, when its integers turned out to be 0 and 1 only.
    #[must_use]
    pub fn second_pass(self) -> Option<Self> {
        (self.has_one && !self.has_byte && !self.unit_integers).then_some(Self {
            unit_integers: true,
            ..Self::default()
        })
    }
}
