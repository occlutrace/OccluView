//! Occlusal contact colour laws: band edges and an ordered stop table.

use std::sync::OnceLock;

use crate::oklab::{
    linear_to_oklab, linear_to_srgb, oklab_to_linear, srgb_to_linear, to_u8, Oklab,
};

/// Minimum settable penetration depth, in millimetres.
pub const LOAD_MIN_MM: f64 = 0.05;

/// Maximum settable penetration depth, in millimetres.
pub const LOAD_MAX_MM: f64 = 0.60;

/// Maximum stops in a compiled GPU table; matches the shader array length.
pub const MAX_CONTACT_STOPS: usize = 16;

/// Named contact colour law with band edges and display stops.
#[derive(Debug)]
pub struct ContactLaw {
    /// Stable short identifier, such as `"clinical"`.
    pub id: &'static str,
    /// Widest gap painted, in millimetres; farther gaps are unpainted.
    pub paint_far_mm: f64,
    /// Width over which paint fades in from the far edge, in millimetres.
    pub far_fade_mm: f64,
    /// Penetration depth this law calls fully loaded; the slider moves it.
    pub load_mm: f64,
    /// Deepest penetration depth the law colours, in millimetres.
    pub clamp_mm: f64,
    /// `(mm, display sRGB)` per stop, descending from the far edge to the deep clamp.
    pub stops: &'static [(f64, [u8; 3])],
    oklab: OnceLock<Vec<Oklab>>,
}

/// Digital articulating paper: paints only where the arches meet, coloured by load.
pub static TIGHTNESS: ContactLaw = ContactLaw {
    id: "tightness",
    paint_far_mm: 0.01,
    far_fade_mm: 0.01,
    load_mm: 0.22,
    clamp_mm: 0.5,
    stops: &[
        (0.01, [29, 78, 216]), // tolerance band
        (0.0, [29, 78, 216]),
        (-0.03, [21, 149, 201]),
        (-0.06, [18, 171, 143]),
        (-0.09, [64, 192, 87]),
        (-0.12, [183, 203, 39]),
        (-0.15, [252, 196, 25]),
        (-0.18, [251, 106, 26]),
        (-0.22, [239, 62, 54]),
        (-0.32, [193, 39, 45]),
        (-0.5, [122, 18, 18]),
    ],
    oklab: OnceLock::new(),
};

/// The T-Scan convention: proximity painted blue through touch and red load.
pub static CLINICAL: ContactLaw = ContactLaw {
    id: "clinical",
    paint_far_mm: 0.2,
    far_fade_mm: 0.06,
    load_mm: 0.12,
    clamp_mm: 0.35,
    stops: &[
        (0.2, [165, 216, 255]),
        (0.12, [77, 171, 247]),
        (0.06, [59, 201, 219]),
        (0.025, [105, 219, 124]),
        (0.0, [255, 212, 59]),
        (-0.025, [255, 146, 43]),
        (-0.06, [250, 82, 82]),
        (-0.12, [224, 49, 49]),
        (-0.35, [140, 17, 17]),
    ],
    oklab: OnceLock::new(),
};

/// Compiled law as a fixed-size `Copy` GPU payload.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StopTable {
    /// `(mm, L, a, b)` per stop, descending; unused slots zeroed.
    pub stops: [[f32; 4]; MAX_CONTACT_STOPS],
    /// Number of valid stops in `stops`.
    pub count: u32,
    /// `(far end mm, span mm, widest painted gap mm, far-edge feather mm)`.
    pub ramp: [f32; 4],
    /// Reserved; no path reads this slot.
    pub gap: [f32; 2],
}

/// A law plus the slider's penetration depth. The gap side never scales.
#[derive(Clone, Copy, Debug)]
pub struct ContactScale {
    law: &'static ContactLaw,
    load_scale: f64,
}

impl ContactScale {
    /// Scale for `law` reaching full load at `load_mm`; non-finite uses the law's depth.
    pub fn new(law: &'static ContactLaw, load_mm: f64) -> Self {
        let load = if load_mm.is_finite() {
            load_mm.clamp(LOAD_MIN_MM, LOAD_MAX_MM)
        } else {
            law.load_mm
        };
        Self {
            law,
            load_scale: load / law.load_mm,
        }
    }

    /// The law this scale was built from.
    pub fn law(&self) -> &'static ContactLaw {
        self.law
    }

    /// Clamped penetration depth where the scale reaches full load, in millimetres.
    pub fn load_mm(&self) -> f64 {
        self.law.load_mm * self.load_scale
    }

    /// Position of stop `index` after scaling; the deepest is capped at the probe reach.
    pub fn stop_mm(&self, index: usize) -> f64 {
        self.law.stops.get(index).map_or(0.0, |(mm, _)| {
            if *mm < 0.0 {
                (mm * self.load_scale).max(-crate::SEARCH_RADIUS_MM)
            } else {
                *mm
            }
        })
    }

    /// Paint opacity at `signed_mm`, delegated unscaled to the law.
    pub fn paint_weight_at(&self, signed_mm: f64) -> f64 {
        self.law.paint_weight_at(signed_mm)
    }

    /// Whether `signed_mm` falls inside the painted range.
    pub fn is_painted(&self, signed_mm: f64) -> bool {
        signed_mm.is_finite() && signed_mm <= self.law.paint_far_mm
    }

    /// Display sRGB with the far feather in alpha; non-finite is unpainted.
    pub fn color_at(&self, signed_mm: f64) -> [u8; 4] {
        let weight = self.paint_weight_at(signed_mm);
        if weight <= 0.0 {
            return [0, 0, 0, 0];
        }
        let Some(colour) = self.interpolate_oklab(signed_mm) else {
            return [0, 0, 0, 0];
        };
        let [red, green, blue] = linear_to_srgb(oklab_to_linear(colour));
        [red, green, blue, to_u8(weight)]
    }

    /// Compile the scaled stops into a fixed-size GPU payload.
    pub fn stop_table(&self) -> StopTable {
        let mut table = StopTable {
            stops: [[0.0; 4]; MAX_CONTACT_STOPS],
            count: 0,
            ramp: [0.0, 0.0, 0.0, 0.0],
            gap: [0.0, 0.0],
        };
        let Some(oklab) = self.compiled_oklab() else {
            return table;
        };
        let count = self.law.stops.len().min(MAX_CONTACT_STOPS);
        if count == 0 || oklab.len() < count {
            return table;
        }
        for (index, colour) in oklab.iter().take(count).enumerate() {
            table.stops[index] = [
                to_f32(self.stop_mm(index)),
                to_f32(colour.lightness),
                to_f32(colour.green_red),
                to_f32(colour.blue_yellow),
            ];
        }
        let far = self.stop_mm(0);
        let deepest = self.stop_mm(count - 1);
        table.count = to_u32(count);
        table.ramp = [
            to_f32(far),
            to_f32(far - deepest),
            to_f32(self.law.paint_far_mm),
            to_f32(self.law.far_fade_mm),
        ];
        table
    }

    fn compiled_oklab(&self) -> Option<&[Oklab]> {
        let compiled = self.law.oklab.get_or_init(|| {
            self.law
                .stops
                .iter()
                .map(|(_, srgb)| linear_to_oklab(srgb_to_linear(*srgb)))
                .collect()
        });
        if compiled.len() == self.law.stops.len() {
            Some(compiled.as_slice())
        } else {
            None
        }
    }

    /// Piecewise-linear in Oklab between the stops, clamped to the end stops.
    fn interpolate_oklab(&self, signed_mm: f64) -> Option<Oklab> {
        let oklab = self.compiled_oklab()?;
        let last = oklab.len().checked_sub(1)?;
        let value = signed_mm.clamp(self.stop_mm(last), self.stop_mm(0));
        for index in 0..last {
            let high_mm = self.stop_mm(index);
            let low_mm = self.stop_mm(index + 1);
            if value > high_mm || value < low_mm {
                continue;
            }
            let span = high_mm - low_mm;
            let t = if span <= 0.0 {
                0.0
            } else {
                (high_mm - value) / span
            };
            let high = *oklab.get(index)?;
            let low = *oklab.get(index + 1)?;
            return Some(high.mix(low, t));
        }
        oklab.get(last).copied()
    }
}

impl ContactLaw {
    /// Paint opacity at `signed_mm` from the law's bands; the gap side does not scale.
    pub fn paint_weight_at(&self, signed_mm: f64) -> f64 {
        if !signed_mm.is_finite() || signed_mm > self.paint_far_mm {
            return 0.0;
        }
        if self.far_fade_mm <= 0.0 || signed_mm <= self.paint_far_mm - self.far_fade_mm {
            return 1.0;
        }
        let t = ((self.paint_far_mm - signed_mm) / self.far_fade_mm).clamp(0.0, 1.0);
        // t*t*(3 - 2t), the smoothstep the shader mirrors.
        t * t * t.mul_add(-2.0, 3.0)
    }
}

#[allow(clippy::cast_possible_truncation)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

/// A count narrowed for the GPU payload, saturating rather than wrapping.
#[allow(clippy::cast_possible_truncation)]
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
