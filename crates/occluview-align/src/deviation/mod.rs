//! Signed nearest-surface deviation of a moving mesh against a fixed surface.
//!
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
    /// Positive on the side the fixed pseudonormal points to: the facet normal on a
    /// face, the normalized sum of unit face normals on an edge (the facet normal if
    /// that sum cancels), and the angle-weighted vertex normal at a corner.
    #[default]
    Match,
    /// Negates the sign.
    Inverted,
    /// Unsigned distance; every value is non-negative.
    Ignored,
}

/// Opaque gray RGBA for a vertex without a usable deviation.
pub const NO_DATA_COLOR: [u8; 4] = [128, 128, 128, 255];

/// Why a vertex did or did not produce a deviation value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validity {
    /// Finite deviation measured within the influence radius.
    Measured,
    /// No fixed surface in reach, or the query was cancelled.
    OutOfReach,
    /// Nearest point is on the fixed rim and the offset is more than about 15 degrees
    /// from the pseudonormal axis.
    BeyondBorder,
    /// Nearest fixed normal has near-zero length.
    DegenerateNormal,
    /// A coordinate or the distance is not finite or exceeds the `f32` range.
    NonFinite,
    /// Vertex is masked out of measurement.
    Excluded,
}

/// Inputs for one deviation pass over the moving mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationSettings {
    /// Maximum accepted distance to the fixed surface, in millimeters; a hit at
    /// exactly this distance counts. Non-positive or non-finite values leave no
    /// vertex [`Validity::Measured`].
    pub influence_radius_mm: f64,
    /// Sign convention applied to each measured distance.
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
    /// Why each vertex has or lacks a value; parallel to `signed_mm`.
    pub validity: Vec<Validity>,
}

/// Counts of vertices without a deviation, split by cause.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unmeasured {
    /// Vertices masked out before measurement.
    pub excluded: u32,
    /// Vertices with no surface in reach, beyond the border, or cancelled.
    pub out_of_reach: u32,
    /// Vertices with a non-finite value, degenerate normal or non-finite distance.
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
    /// Vertices that contributed a finite value to the statistics.
    pub measured: u32,
    /// Vertices without a usable deviation, grouped by reason.
    pub unmeasured: Unmeasured,
    /// Distribution over the measured values; `None` below [`MIN_MEASURED`].
    pub summary: Option<DeviationSummary>,
}

/// Fewest measured vertices that produce a summary.
pub const MIN_MEASURED: u32 = 32;

/// Distribution of measured deviations; lengths in millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationSummary {
    /// Fraction of measured vertices with magnitude at or below the tolerance.
    pub within_tolerance: f64,
    /// Mean absolute deviation in millimeters.
    pub mean_abs: f64,
    /// Root mean square deviation in millimeters.
    pub rms: f64,
    /// Median signed deviation in millimeters.
    pub median: f64,
    /// 95th percentile of absolute deviation: the `ceil(0.95 n)`-th smallest magnitude.
    pub p95: f64,
    /// Largest absolute deviation in millimeters.
    pub max_abs: f64,
}

/// Color mapping that either discards or preserves the sign.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RampMode {
    /// Color by absolute deviation, so both sides read alike.
    #[default]
    Magnitude,
    /// Color by signed deviation, blue below zero and red above.
    Signed,
}

/// Display and tolerance settings for coloring a deviation map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RampSettings {
    /// Lower end of the color range, in millimeters; `NaN` reads as 0 and a positive finite
    /// `scale_mm` clamps it into `0..=scale_mm`.
    pub min_mm: f64,
    /// Magnitude reaching a ramp end, in millimeters; non-positive or non-finite maps every
    /// non-zero magnitude to an end stop.
    pub scale_mm: f64,
    /// Tolerance carried from the caller's settings; the color mapping ignores it.
    pub tolerance_mm: f64,
    /// Equal steps across the magnitude range; `None` or zero keeps the ramp continuous.
    pub bands: Option<u32>,
    /// Selects magnitude-only or signed coloring; defaults to magnitude.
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
