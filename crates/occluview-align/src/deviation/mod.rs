//! Signed nearest-surface deviation of a moving mesh against a fixed surface.
//! Lengths in millimeters; colors are display-only and do not feed the statistics.

mod measure;
mod ramp;
mod stats;

pub use measure::deviation;
pub(crate) use measure::measured_hit_with_scratch;
pub use ramp::{deviation_colors, ramp_color, suggested_scale_mm};
pub use stats::deviation_stats;

/// Sign convention applied to each measured distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Orientation {
    #[default]
    Match,
    Inverted,
    Ignored,
}

/// Opaque gray RGBA for a vertex without a usable deviation.
pub const NO_DATA_COLOR: [u8; 4] = [128, 128, 128, 255];

/// Why a vertex did or did not produce a deviation value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validity {
    Measured,
    OutOfReach,
    BeyondBorder,
    DegenerateNormal,
    NonFinite,
    Excluded,
}

/// Inputs for one deviation pass over the moving mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationSettings {
    /// Maximum accepted distance in mm, inclusive; non-positive or non-finite leaves no [`Validity::Measured`].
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

/// Deviations for every moving vertex, indexed as the input mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviationMap {
    /// Signed distance in millimeters; unmeasured entries are `0.0`.
    pub signed_mm: Vec<f32>,
    pub validity: Vec<Validity>,
}

/// Counts of vertices without a deviation, split by cause.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unmeasured {
    pub excluded: u32,
    pub out_of_reach: u32,
    pub unusable: u32,
}

impl Unmeasured {
    /// Sum of the three counts, saturating at `u32::MAX`.
    #[must_use]
    pub const fn total(self) -> u32 {
        self.excluded
            .saturating_add(self.out_of_reach)
            .saturating_add(self.unusable)
    }
}

/// Counts plus a distribution over the measured values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationStats {
    pub measured: u32,
    pub unmeasured: Unmeasured,
    /// Distribution over the measured values; `None` below [`MIN_MEASURED`].
    pub summary: Option<DeviationSummary>,
}

/// Fewest measured vertices that produce a summary.
pub const MIN_MEASURED: u32 = 32;

/// Distribution of measured deviations; lengths in millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationSummary {
    pub within_tolerance: f64,
    pub mean_abs: f64,
    pub rms: f64,
    pub median: f64,
    pub p95: f64,
    pub max_abs: f64,
}

/// Color mapping that either discards or preserves the sign.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RampMode {
    #[default]
    Magnitude,
    Signed,
}

/// Display and tolerance settings for coloring a deviation map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RampSettings {
    /// Lower end of the color range in mm; `NaN` reads as 0.
    pub min_mm: f64,
    /// Magnitude reaching a ramp end in mm; non-positive or non-finite maps every non-zero magnitude to an end stop.
    pub scale_mm: f64,
    /// Tolerance carried from the caller's settings; the color mapping ignores it.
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
