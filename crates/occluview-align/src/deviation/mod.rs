//! Signed nearest-surface deviation maps, statistics and colour.
//!
//! Only measured vertices supply the numeric summary; unmeasured vertices are
//! counted by cause. [`crate::observability()`] reports motions surface
//! distance cannot see.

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
    /// Accept a correspondence only where the surfaces face the same way.
    #[default]
    Match,
    /// Accept only where they face opposite ways. Use this for a fixed mesh
    /// whose winding is inverted.
    Inverted,
    /// Accept either.
    Ignored,
}

/// Colour for a vertex whose deviation could not be measured.
pub const NO_DATA_COLOR: [u8; 4] = [128, 128, 128, 255];

/// Why a vertex does or does not carry a measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validity {
    /// The value is a real measurement.
    Measured,
    /// No fixed surface within the influence radius.
    OutOfReach,
    /// The nearest fixed surface is its open border (or the rim of a region
    /// excluded from it) and the vertex lies off to the side of it: its
    /// counterpart is beyond what the fixed scan covers, and the distance to
    /// the rim is not a deviation.
    BeyondBorder,
    /// The fixed surface there has no usable normal.
    DegenerateNormal,
    /// The moving vertex or its measured distance is not a finite f32 value.
    NonFinite,
    /// The operator painted this vertex out of the comparison.
    Excluded,
}

/// What to measure and how far to look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationSettings {
    /// Farthest a moving vertex may look for fixed surface, in millimetres.
    pub influence_radius_mm: f64,
    /// How the two surfaces are taken to face each other.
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
    /// Signed distance in millimetres. Positive means the moving surface lies
    /// outside the fixed one along its outward normal.
    pub signed_mm: Vec<f32>,
    /// Whether each entry is a measurement.
    pub validity: Vec<Validity>,
}

/// Vertices with no measurement, by cause.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unmeasured {
    /// Painted out of the comparison by the operator.
    pub excluded: u32,
    /// No fixed surface opposite: none within the influence radius, or only
    /// the fixed scan's open border (see [`Validity::BeyondBorder`]).
    pub out_of_reach: u32,
    /// The vertex, or the surface under it, is not usable data.
    pub unusable: u32,
}

impl Unmeasured {
    /// Every vertex that carries no measurement.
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
    /// Vertices that carry a measurement.
    pub measured: u32,
    /// Vertices that do not carry a measurement, by cause.
    pub unmeasured: Unmeasured,
    /// Statistics over measured vertices; absent when fewer than [`MIN_MEASURED`] were measured. Absence is not zero.
    pub summary: Option<DeviationSummary>,
}

/// Fewest measured vertices that can characterise a surface; below it the summary is absent.
pub const MIN_MEASURED: u32 = 32;

/// What a measurement found, once there was enough of it to say anything.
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
    /// Largest absolute deviation, in millimetres: the directed Hausdorff
    /// distance from the measured moving vertices to the fixed surface.
    pub max_abs: f64,
}

/// Which colour scheme the map uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RampMode {
    /// Green at zero, red at the display scale: absolute deviation, the primary
    /// Align Meshes reading.
    #[default]
    Magnitude,
    /// Blue below, green at zero, red above: signed deviation for diagnostics.
    Signed,
}

/// How to turn measurements into colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RampSettings {
    /// Absolute deviation at the cool end of the displayed ramp, in mm.
    pub min_mm: f64,
    /// Deviation mapped to the ramp ends, in millimetres.
    pub scale_mm: f64,
    /// Tolerance band, in millimetres. It is used by statistics only; it must
    /// not flatten the displayed deviation ramp.
    pub tolerance_mm: f64,
    /// Steps per side for a banded ramp; `None` is continuous. A stepped map
    /// shows where a boundary falls far more sharply than a smooth one.
    pub bands: Option<u32>,
    /// Which colour scheme to paint with.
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
