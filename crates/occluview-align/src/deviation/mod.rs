//! Signed nearest-surface deviation maps, statistics and colour.

mod measure;
mod ramp;
mod stats;

#[cfg(test)]
use ramp::MAGNITUDE_RAMP;
pub(crate) use measure::measured_hit_with_scratch;
pub use measure::deviation;
pub use ramp::{deviation_colors, ramp_color, suggested_scale_mm};
pub use stats::deviation_stats;

/// Direction convention for signing a measured distance against the fixed surface normal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Sign by the fixed surface normal, so a vertex outside reads positive.
    #[default]
    Match,
    /// Negate that sign, so a vertex inside reads positive.
    Inverted,
    /// Use unsigned distance, so every value is non-negative.
    Ignored,
}

/// Opaque grey RGBA written where no deviation was measured.
pub const NO_DATA_COLOR: [u8; 4] = [128, 128, 128, 255];

/// Reason a vertex did or did not produce a deviation value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validity {
    /// A finite deviation was measured within the influence radius.
    Measured,
    /// No fixed surface lies within the influence radius, or the search was cancelled.
    OutOfReach,
    /// Nearest point lies on the fixed mesh rim, with the vertex not standing over it.
    BeyondBorder,
    /// The nearest fixed surface normal has near-zero length.
    DegenerateNormal,
    /// A vertex coordinate or the distance is not finite.
    NonFinite,
    /// The vertex is masked out of measurement.
    Excluded,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationSettings {
    /// Farthest a moving vertex may look for fixed surface, in millimetres.
    pub influence_radius_mm: f64,
    pub orientation: Orientation,
}

impl Default for DeviationSettings {
    fn default() -> Self {
        Self {
            influence_radius_mm: 2.0,
            orientation: Orientation::Match,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeviationMap {
    /// Signed distance in millimetres; positive means outside the fixed surface.
    pub signed_mm: Vec<f32>,
    pub validity: Vec<Validity>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unmeasured {
    pub excluded: u32,
    pub out_of_reach: u32,
    pub unusable: u32,
}

impl Unmeasured {
    #[must_use]
    pub const fn total(self) -> u32 {
        self.excluded
            .saturating_add(self.out_of_reach)
            .saturating_add(self.unusable)
    }
}

/// Summary over measured vertices; `summary` is `None` below [`MIN_MEASURED`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationStats {
    pub measured: u32,
    pub unmeasured: Unmeasured,
    pub summary: Option<DeviationSummary>,
}

pub const MIN_MEASURED: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationSummary {
    pub within_tolerance: f64,
    pub mean_abs: f64,
    pub rms: f64,
    pub median: f64,
    pub p95: f64,
    pub max_abs: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RampMode {
    #[default]
    Magnitude,
    Signed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RampSettings {
    pub min_mm: f64,
    pub scale_mm: f64,
    /// Used by statistics only; it does not flatten the displayed ramp.
    pub tolerance_mm: f64,
    pub bands: Option<u32>,
    pub mode: RampMode,
}

impl Default for RampSettings {
    fn default() -> Self {
        Self {
            min_mm: 0.0,
            scale_mm: 0.10,
            tolerance_mm: 0.01,
            bands: None,
            mode: RampMode::Magnitude,
        }
    }
}

#[cfg(test)]
mod border_tests;
#[cfg(test)]
mod measure_tests;
#[cfg(test)]
mod ramp_tests;
#[cfg(test)]
mod stats_tests;
#[cfg(test)]
mod test_support;
