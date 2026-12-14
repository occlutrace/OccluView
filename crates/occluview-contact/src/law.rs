//! Occlusal contact color laws: band edges and an ordered stop table.

use std::sync::OnceLock;

use crate::narrow::{to_f32, to_u32};
use crate::oklab::{
    linear_to_oklab, linear_to_srgb, oklab_to_linear, srgb_to_linear, to_u8, Oklab,
};

/// Minimum settable penetration depth, in millimeters.
pub const LOAD_MIN_MM: f64 = 0.05;

/// Maximum settable penetration depth, in millimeters.
pub const LOAD_MAX_MM: f64 = 0.60;

/// Maximum stops in a compiled stop table; matches the shader array length.
pub const MAX_CONTACT_STOPS: usize = 16;

/// Named contact color law with band edges and display stops.
#[derive(Debug)]
pub struct ContactLaw {
    /// Stable short identifier, such as `"clinical"`.
    pub id: &'static str,
    /// Widest gap in the paint gate, in millimeters; the far edge fades to zero
    /// opacity and farther gaps are unpainted.
    pub paint_far_mm: f64,
    /// Width over which paint fades in from the far edge, in millimeters.
    pub far_fade_mm: f64,
    /// Penetration depth mapped to the red stop, in millimeters;
    /// [`ContactScale`] can rescale it.
    pub load_mm: f64,
    /// Magnitude of the deepest stop in `stops`, in millimeters. Runtime
    /// scaling can move or cap that stop; [`ContactScale::stop_mm`] is the
    /// authoritative value.
    pub clamp_mm: f64,
    /// `(mm, display sRGB)` per stop, descending from the far edge to the
    /// deepest stop.
    pub stops: &'static [(f64, [u8; 3])],
    oklab: OnceLock<Vec<Oklab>>,
}

/// Digital articulating paper: paints only the contact band, colored by
/// penetration depth.
pub static TIGHTNESS: ContactLaw = ContactLaw {
    id: "tightness",
    paint_far_mm: 0.01,
    far_fade_mm: 0.01,
    load_mm: 0.22,
    clamp_mm: 0.5,
    stops: &[
        (0.01, [29, 78, 216]), // far edge of the proximity band
        (0.0, [29, 78, 216]), // zero-gap stop; same blue as the far edge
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

/// Proximity law: pale blue at the far gap, yellow at touch, red at depth.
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

/// A law compiled to scaled stop positions and Oklab colors for the renderer's
/// GPU uniform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StopTable {
    /// `(mm, L, a, b)` per stop, descending; unused slots zeroed.
    pub stops: [[f32; 4]; MAX_CONTACT_STOPS],
    /// Number of valid stops in `stops`.
    pub count: u32,
    /// `(far stop mm, span mm, paint gate far edge mm, feather width mm)`;
    /// the renderer reads only the paint gate and feather. The first two are
    /// derived from the end stops.
    pub ramp: [f32; 4],
    /// Reserved; written as zero and not read by the renderer.
    pub gap: [f32; 2],
}

/// A law plus a requested penetration depth. The gap side never scales.
#[derive(Clone, Copy, Debug)]
pub struct ContactScale {
    law: &'static ContactLaw,
    load_scale: f64,
}

impl ContactScale {
    /// Scale for `law` that maps the law's default depth to the requested depth,
    /// clamped to the range from [`LOAD_MIN_MM`] to [`LOAD_MAX_MM`]; a non-finite
    /// request uses the law's default.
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

    /// Clamped penetration depth the scale maps the law's red stop to, in
    /// millimeters.
    pub fn load_mm(&self) -> f64 {
        self.law.load_mm * self.load_scale
    }

    /// Position of stop `index` after scaling, in millimeters; a negative stop
    /// is clamped no deeper than `-SEARCH_RADIUS_MM`, and an out-of-range
    /// `index` reads `0.0`.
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

    /// Whether `signed_mm` is inside the paint gate, inclusive of the far edge.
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

    /// Compile the scaled stops and paint gate into fixed-size arrays for the renderer.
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
        // Walk no further than the payload `stop_table` and the shader carry.
        let last = oklab.len().min(MAX_CONTACT_STOPS).checked_sub(1)?;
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
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]

    use super::*;

    /// Seventeen stops, one more than the shader payload carries.
    static SEVENTEEN_STOPS: ContactLaw = ContactLaw {
        id: "seventeen-stop-test-law",
        paint_far_mm: 0.2,
        far_fade_mm: 0.0,
        load_mm: 0.5,
        clamp_mm: 0.5,
        stops: &[
            (0.0, [255, 255, 255]),
            (-0.01, [240, 240, 240]),
            (-0.02, [225, 225, 225]),
            (-0.03, [210, 210, 210]),
            (-0.04, [195, 195, 195]),
            (-0.05, [180, 180, 180]),
            (-0.06, [165, 165, 165]),
            (-0.07, [150, 150, 150]),
            (-0.08, [135, 135, 135]),
            (-0.09, [120, 120, 120]),
            (-0.10, [105, 105, 105]),
            (-0.11, [90, 90, 90]),
            (-0.12, [75, 75, 75]),
            (-0.13, [60, 60, 60]),
            (-0.14, [45, 45, 45]),
            (-0.15, [30, 30, 30]),
            (-0.16, [255, 0, 255]),
        ],
        oklab: OnceLock::new(),
    };

    #[test]
    fn stops_past_the_payload_cap_are_clamped_identically() {
        let scale = ContactScale::new(&SEVENTEEN_STOPS, SEVENTEEN_STOPS.load_mm);
        let table = scale.stop_table();
        assert_eq!(
            scale.color_at(-0.16),
            scale.color_at(f64::from(table.stops[15][0]))
        );
    }
}
