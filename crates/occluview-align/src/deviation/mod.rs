//! Signed nearest-surface deviation of a moving mesh against a fixed surface.
//!
//! Distances are in millimeters. Under [`Orientation::Match`] a measured value is
//! positive on the side the fixed facet normals point to and negative on the other
//! side; reversing the fixed triangle winding flips the sign. [`Orientation::Ignored`]
//! stores magnitudes. Every moving vertex has an entry in [`DeviationMap`], and
//! [`Validity`] names why a value is absent. Statistics weight measured vertices
//! equally; colors are display-only and are not read by the statistics.

mod measure;
mod ramp;
mod stats;

pub(crate) use measure::measured_hit_with_scratch;
pub use measure::deviation;
pub use ramp::{deviation_colors, ramp_color, suggested_scale_mm};
pub use stats::deviation_stats;

/// Sign convention for a measured distance along the closest fixed feature's pseudonormal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Sign along that pseudonormal: positive on the side the fixed facet normals point to.
    #[default]
    Match,
    /// Negates that sign, so a vertex on the opposite side reads positive.
    Inverted,
    /// Use unsigned distance, so every value is non-negative.
    Ignored,
}

/// Opaque gray RGBA for a vertex without a usable deviation.
pub const NO_DATA_COLOR: [u8; 4] = [128, 128, 128, 255];

/// Reason a vertex did or did not produce a deviation value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validity {
    /// A finite deviation was measured within the influence radius.
    Measured,
    /// No fixed surface lies within the influence radius, or the query was cancelled
    /// or interrupted.
    OutOfReach,
    /// Nearest point lies on the fixed mesh rim, with the vertex not standing over it.
    BeyondBorder,
    /// The nearest fixed surface normal has near-zero length.
    DegenerateNormal,
    /// A vertex coordinate or the distance is not finite, or the distance exceeds the `f32` range.
    NonFinite,
    /// The vertex is masked out of measurement.
    Excluded,
}

/// Inputs for one deviation pass over the moving mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationSettings {
    /// Maximum distance accepted from a moving vertex to the fixed surface, in millimeters; farther vertices read [`Validity::OutOfReach`].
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
    /// Signed distance in millimeters under [`Orientation::Match`]: positive on the
    /// side the fixed facet normals point to and negative on the other side.
    /// [`Orientation::Inverted`] negates the sign and [`Orientation::Ignored`] stores
    /// the unsigned distance. Entries that were not measured are `0.0`, so check
    /// `validity` before using a value.
    pub signed_mm: Vec<f32>,
    /// Why each vertex has or lacks a value; parallel to `signed_mm`.
    pub validity: Vec<Validity>,
}

/// Counts of vertices without a deviation, split by cause.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unmeasured {
    /// Vertices masked out before measurement.
    pub excluded: u32,
    /// Vertices with no surface in reach, lying beyond the border, or left unmeasured
    /// by a cancelled or interrupted query.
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

/// Statistics for one map: counts plus a distribution over the measured values;
/// `summary` is `None` below [`MIN_MEASURED`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviationStats {
    /// Vertices that contributed a finite value to the statistics.
    pub measured: u32,
    /// Vertices without a usable deviation, grouped by reason.
    pub unmeasured: Unmeasured,
    /// Distribution over the measured values; `None` when too few are present.
    pub summary: Option<DeviationSummary>,
}

/// Fewest measured vertices that produce a summary.
pub const MIN_MEASURED: u32 = 32;

/// Distribution of measured deviations; lengths in millimeters and
/// `within_tolerance` as a fraction.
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
    /// 95th percentile of absolute deviation in millimeters: the `ceil(0.95 n)`-th smallest magnitude.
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
    /// Lower end of the color range, in millimeters: magnitudes at or below it share
    /// the zero color, the coolest stop in magnitude mode and the center in signed
    /// mode. A positive finite `scale_mm` clamps this end into `0..=scale_mm`.
    pub min_mm: f64,
    /// Magnitude at which the color reaches a ramp end, in millimeters; larger values
    /// clamp. Zero, negative or non-finite `scale_mm` maps exact zero to the zero color
    /// and every other magnitude to an end stop.
    pub scale_mm: f64,
    /// Tolerance carried from the caller's settings; the color mapping ignores it.
    pub tolerance_mm: f64,
    /// Divide the magnitude range into this many equal steps; signed mode mirrors them
    /// about zero. `None` or zero keeps the ramp continuous.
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
