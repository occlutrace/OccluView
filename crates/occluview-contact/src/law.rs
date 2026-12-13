//! The occlusal contact colour laws: band edges and an ordered stop table.
//!
//! [`TIGHTNESS`] marks only where the arches meet, coloured by depth.
//! [`CLINICAL`] paints the approach as well. Both compile to one [`StopTable`],
//! so the CPU evaluator and shader interpolate the same Oklab stops.
//!
//! Colour rationale: red sits on the load side, the far edge leaves by alpha
//! rather than turning pale, and Oklab interpolation keeps mid-colours vivid.

use std::sync::OnceLock;

use crate::oklab::{
    linear_to_oklab, linear_to_srgb, oklab_to_linear, srgb_to_linear, to_u8, Oklab,
};

/// Narrowest "heavy at" depth the slider offers, in millimetres.
///
/// Below this the ramp is inside one scan's noise.
pub const LOAD_MIN_MM: f64 = 0.05;

/// Widest "heavy at" depth the slider offers, in millimetres.
///
/// Past this nothing on the ramp reads as a contact.
pub const LOAD_MAX_MM: f64 = 0.60;

/// Most stops a compiled [`StopTable`] carries.
///
/// The table is a fixed-size GPU payload, so this is a bound, not a dynamic
/// length: a law with more stops would truncate on the GPU while
/// [`ContactScale::color_at`] interpolates every stop on the CPU, so the
/// picture and the numbers would come apart.
pub const MAX_CONTACT_STOPS: usize = 16;

/// One colour law, as data.
///
/// Public so callers can read the bands and the reach. Only `static` instances
/// exist, because the Oklab form is memoised inside.
#[derive(Debug)]
pub struct ContactLaw {
    /// Short name of the law: `"tightness"` or `"clinical"`.
    pub id: &'static str,
    /// Field values above this stay unpainted base surface.
    pub paint_far_mm: f64,
    /// Feather width at the far edge, where paint fades into the surface.
    pub far_fade_mm: f64,
    /// Penetration depth this law calls fully loaded, where the ramp turns red.
    /// This is the number the slider moves.
    pub load_mm: f64,
    /// Penetration past this clamps to the last stop, so one gross interference
    /// cannot flatten the useful part of the ramp.
    pub clamp_mm: f64,
    /// `(millimetres, display sRGB)` per stop, descending in millimetres from
    /// the far edge down to the deep clamp. The evaluator relies on that order.
    pub stops: &'static [(f64, [u8; 3])],
    /// Oklab form of `stops`, built once on first use.
    oklab: OnceLock<Vec<Oklab>>,
}

/// Digital articulating paper: only where the arches meet, coloured by how hard.
///
/// Nothing is painted where the teeth do not touch. The far gate is a ten
/// micrometre measurement tolerance, and inside it only opacity changes, so a
/// vertex fades instead of drifting to another colour.
pub static TIGHTNESS: ContactLaw = ContactLaw {
    id: "tightness",
    paint_far_mm: 0.01,
    far_fade_mm: 0.01,
    load_mm: 0.22,
    clamp_mm: 0.5,
    stops: &[
        (0.01, [29, 78, 216]), // #1d4ed8 the tolerance, carrying the touch colour flat
        (0.0, [29, 78, 216]),  // #1d4ed8 the touch line: the lightest contact there is
        (-0.03, [21, 149, 201]), // #1595c9
        (-0.06, [18, 171, 143]), // #12ab8f
        (-0.09, [64, 192, 87]), // #40c057 a normal working contact
        (-0.12, [183, 203, 39]), // #b7cb27 about one thickness of articulating paper
        (-0.15, [252, 196, 25]), // #fcc419 firm
        (-0.18, [251, 106, 26]), // #fb6a1a strong, on its way to red
        (-0.22, [239, 62, 54]), // #ef3e36 red starts here
        (-0.32, [193, 39, 45]), // #c1272d heavy
        (-0.5, [122, 18, 18]), // #7a1212 gross interference
    ],
    oklab: OnceLock::new(),
};

/// The T-Scan convention: blue is safe proximity, red is load, and the approach
/// is painted as well as the contact.
///
/// Use this when the question is how close the antagonist is, not where it
/// touches.
pub static CLINICAL: ContactLaw = ContactLaw {
    id: "clinical",
    paint_far_mm: 0.2,
    far_fade_mm: 0.06,
    load_mm: 0.12,
    clamp_mm: 0.35,
    stops: &[
        (0.2, [165, 216, 255]),   // #a5d8ff far fade edge, barely visible
        (0.12, [77, 171, 247]),   // #4dabf7 the calm zone
        (0.06, [59, 201, 219]),   // #3bc9db still calm, approaching the warm transition
        (0.025, [105, 219, 124]), // #69db7c light proximity, about to graze
        (0.0, [255, 212, 59]),    // #ffd43b exact touch
        (-0.025, [255, 146, 43]), // #ff922b initial penetration
        (-0.06, [250, 82, 82]),   // #fa5252 loaded contact
        (-0.12, [224, 49, 49]),   // #e03131 heavy load
        (-0.35, [140, 17, 17]),   // #8c1111 deep interference
    ],
    oklab: OnceLock::new(),
};

/// The compiled law as the GPU renderer consumes it: a fixed-size `Copy` payload
/// that crosses into a uniform buffer. The shader re-runs the interpolation the
/// CPU runs in [`ContactScale::color_at`] over the same table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StopTable {
    /// `(mm, L, a, b)` per stop, descending in millimetres; unused slots zeroed.
    ///
    /// `mm` is already scaled by the slider, so the shader never has to know a
    /// penetration stop moves and a gap stop does not.
    pub stops: [[f32; 4]; MAX_CONTACT_STOPS],
    /// Number of live slots in `stops`.
    pub count: u32,
    /// `(far end mm, span mm, widest painted gap mm, far-edge feather mm)`.
    pub ramp: [f32; 4],
    /// Reserved: `(field texture texels per row, 0)`.
    ///
    /// The renderer takes the field width from its own uniform, so no path
    /// reads this slot.
    pub gap: [f32; 2],
}

/// The operator's scale: a law plus the penetration depth the slider moved to.
///
/// The gap side never scales with it.
#[derive(Clone, Copy, Debug)]
pub struct ContactScale {
    law: &'static ContactLaw,
    /// Multiplier on the penetration-side stop positions only.
    load_scale: f64,
}

impl ContactScale {
    /// The scale for `law` with the ramp reaching full load at `load_mm`.
    ///
    /// A non-finite request falls back to the law's own load depth. Every
    /// request is clamped to [`LOAD_MIN_MM`]..=[`LOAD_MAX_MM`], the slider's
    /// range.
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

    /// The law this scale paints with.
    pub fn law(&self) -> &'static ContactLaw {
        self.law
    }

    /// The load depth the ramp reaches full red at, in millimetres.
    pub fn load_mm(&self) -> f64 {
        self.law.load_mm * self.load_scale
    }

    /// Where stop `index` sits on the signed field after the slider moved.
    ///
    /// Only the penetration side scales; the gap side is a measurement
    /// tolerance, so the slider cannot change what counts as touching. The
    /// deepest stop is capped at the probe reach: uncapped it would reach
    /// 1.36 mm (TIGHTNESS) or 1.75 mm (CLINICAL), past [`crate::SEARCH_RADIUS_MM`]
    /// where the field reports [`crate::NO_CONTACT_MM`]. The cap puts the
    /// unreachable tail on the reach, so a maximum-depth reading keeps the
    /// topmost colour. An index past the last stop reads 0.0, exact touch.
    pub fn stop_mm(&self, index: usize) -> f64 {
        self.law.stops.get(index).map_or(0.0, |(mm, _)| {
            if *mm < 0.0 {
                (mm * self.load_scale).max(-crate::SEARCH_RADIUS_MM)
            } else {
                *mm
            }
        })
    }

    /// Paint opacity at `signed_mm`, fully on across the scale and feathered to
    /// zero over the far band with the smoothstep the shader uses. Zero means
    /// bare surface, which is the tightness law's normal result.
    pub fn paint_weight_at(&self, signed_mm: f64) -> f64 {
        self.law.paint_weight_at(signed_mm)
    }

    /// Whether the hover swatch counts this value as inside the map.
    ///
    /// The screen uses the shader's own weight and the counters use
    /// `stats::TOUCH_MM`, which for the tightness law is wider so a measured
    /// area does not fall short by a feather's width. At exactly the far edge
    /// the feather has reached zero, so the map covers the value and the
    /// surface does not; that point is the only difference from
    /// [`Self::color_at`]'s alpha.
    pub fn is_painted(&self, signed_mm: f64) -> bool {
        signed_mm.is_finite() && signed_mm <= self.law.paint_far_mm
    }

    /// The colour at a signed field value: display sRGB, with the far feather
    /// carried in alpha.
    ///
    /// A non-finite value is a vertex that found no opposing surface: it is not
    /// painted, and it is not guessed at.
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

    /// The compiled stop table, with the slider already applied.
    ///
    /// Built per call: at most sixteen `vec4`s, cheaper than tracking a cache
    /// key.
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

    /// The law's stops in Oklab, built once per law.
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
            // `oklab` is always built from `stops` in one place; this guard
            // keeps a future mismatch from indexing a short vector.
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
    /// Paint opacity at `signed_mm` from the law's own bands. The gap side does
    /// not scale with the slider, so this is the law's answer, not the scale's.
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

/// A stop position or colour channel narrowed for the GPU payload.
#[allow(clippy::cast_possible_truncation)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

/// A count narrowed for the GPU payload, saturating rather than wrapping.
#[allow(clippy::cast_possible_truncation)]
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
