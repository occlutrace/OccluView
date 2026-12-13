//! Oklab conversion and mixing for the color laws.
//!
//! Color stops are display sRGB bytes; conversion goes through linear light,
//! and the return path clamps to the displayable gamut. The matrices are
//! Björn Ottosson's Oklab.

/// A color in Oklab, the space the stops are interpolated through.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Oklab {
    pub(super) lightness: f64,
    pub(super) green_red: f64,
    pub(super) blue_yellow: f64,
}

impl Oklab {
    pub(super) fn mix(self, other: Self, t: f64) -> Self {
        Self {
            lightness: self.lightness + (other.lightness - self.lightness) * t,
            green_red: self.green_red + (other.green_red - self.green_red) * t,
            blue_yellow: self.blue_yellow + (other.blue_yellow - self.blue_yellow) * t,
        }
    }
}

/// Display sRGB bytes to linear light (IEC 61966-2-1 transfer function).
pub(super) fn srgb_to_linear(srgb: [u8; 3]) -> [f64; 3] {
    srgb.map(|channel| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// Display sRGB bytes from linear light, clamped to the displayable gamut.
pub(super) fn linear_to_srgb(linear: [f64; 3]) -> [u8; 3] {
    linear.map(|value| {
        let clipped = value.clamp(0.0, 1.0);
        let srgb = if clipped <= 0.003_130_8 {
            clipped * 12.92
        } else {
            1.055_f64.mul_add(clipped.powf(1.0 / 2.4), -0.055)
        };
        to_u8(srgb)
    })
}

/// Linear-light sRGB to Oklab.
pub(super) fn linear_to_oklab(linear: [f64; 3]) -> Oklab {
    let [red, green, blue] = linear;
    let long = 0.412_221_470_8 * red + 0.536_332_536_3 * green + 0.051_445_992_9 * blue;
    let medium = 0.211_903_498_2 * red + 0.680_699_545_1 * green + 0.107_396_956_6 * blue;
    let short = 0.088_302_461_9 * red + 0.281_718_837_6 * green + 0.629_978_700_5 * blue;
    let (long, medium, short) = (long.cbrt(), medium.cbrt(), short.cbrt());
    Oklab {
        lightness: 0.210_454_255_3 * long + 0.793_617_785 * medium - 0.004_072_046_8 * short,
        green_red: 1.977_998_495_1 * long - 2.428_592_205 * medium + 0.450_593_709_9 * short,
        blue_yellow: 0.025_904_037_1 * long + 0.782_771_766_2 * medium - 0.808_675_766 * short,
    }
}

/// Oklab back to linear light, clamped to the displayable gamut.
pub(super) fn oklab_to_linear(colour: Oklab) -> [f64; 3] {
    let long = colour.lightness
        + 0.396_337_777_4 * colour.green_red
        + 0.215_803_757_3 * colour.blue_yellow;
    let medium = colour.lightness
        - 0.105_561_345_8 * colour.green_red
        - 0.063_854_172_8 * colour.blue_yellow;
    let short =
        colour.lightness - 0.089_484_177_5 * colour.green_red - 1.291_485_548 * colour.blue_yellow;
    let (long, medium, short) = (long.powi(3), medium.powi(3), short.powi(3));
    [
        (4.076_741_662_1 * long - 3.307_711_591_3 * medium + 0.230_969_929_2 * short)
            .clamp(0.0, 1.0),
        (-1.268_438_004_6 * long + 2.609_757_401_1 * medium - 0.341_319_396_5 * short)
            .clamp(0.0, 1.0),
        (-0.004_196_086_3 * long - 0.703_418_614_7 * medium + 1.707_614_701 * short)
            .clamp(0.0, 1.0),
    ]
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(super) fn to_u8(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}
