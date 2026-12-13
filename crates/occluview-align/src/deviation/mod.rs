//! Signed nearest-surface deviation maps, statistics and colour.
//!
//! Only measured vertices supply the summary; unmeasured are counted by cause.

mod measure;
mod ramp;
mod stats;

#[cfg(test)]
use ramp::MAGNITUDE_RAMP;
pub(crate) use measure::measured_hit_with_scratch;
pub use measure::deviation;
pub use ramp::{deviation_colors, ramp_color, suggested_scale_mm};
pub use stats::deviation_stats;

/// Which way the two surfaces face each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Only where the surfaces face the same way.
    #[default]
    Match,
    /// Only where they face opposite ways, for a fixed mesh with inverted winding.
    Inverted,
    Ignored,
}

/// Colour for a vertex whose deviation could not be measured.
pub const NO_DATA_COLOR: [u8; 4] = [128, 128, 128, 255];

/// Why a vertex does or does not carry a measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validity {
    Measured,
    /// No fixed surface within the influence radius.
    OutOfReach,
    /// The nearest fixed surface is its open border, so the distance is not a
    /// deviation.
    BeyondBorder,
    DegenerateNormal,
    NonFinite,
    Excluded,
}

/// What to measure and how far to look.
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

/// One signed value and one validity per moving vertex, in vertex order.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviationMap {
    /// Signed distance in millimetres; positive means outside the fixed surface.
    pub signed_mm: Vec<f32>,
    pub validity: Vec<Validity>,
}

/// Vertices with no measurement, by cause.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unmeasured {
    pub excluded: u32,
    /// Nothing opposite: none in reach, or only the fixed scan's open border.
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

/// Summary over the measured vertices only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationStats {
    pub measured: u32,
    pub unmeasured: Unmeasured,
    /// Stats over measured vertices, absent below [`MIN_MEASURED`]. Absence is
    /// not zero.
    pub summary: Option<DeviationSummary>,
}

/// Fewest measured vertices for a summary; below it `summary` is `None`.
pub const MIN_MEASURED: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationSummary {
    /// Share of measured vertices within the tolerance band, 0 to 1.
    pub within_tolerance: f64,
    /// Mean absolute deviation, in millimetres.
    pub mean_abs: f64,
    /// Root-mean-square deviation, in millimetres.
    pub rms: f64,
    /// Median signed deviation, in millimetres.
    pub median: f64,
    /// 95th-percentile absolute deviation, in millimetres.
    pub p95: f64,
    /// Largest absolute deviation, in millimetres; directed Hausdorff distance.
    pub max_abs: f64,
}

/// Which colour scheme the map uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RampMode {
    /// Green at zero, red at the display scale.
    #[default]
    Magnitude,
    /// Blue below, green at zero, red above.
    Signed,
}

/// How to turn measurements into colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RampSettings {
    /// Absolute deviation at the cool end of the displayed ramp, in mm.
    pub min_mm: f64,
    /// Deviation mapped to the ramp ends, in millimetres.
    pub scale_mm: f64,
    /// Tolerance band in millimetres, used by statistics only. It does not
    /// flatten the displayed ramp.
    pub tolerance_mm: f64,
    /// Steps per side for a banded ramp; `None` is continuous.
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
