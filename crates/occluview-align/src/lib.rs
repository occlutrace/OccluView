//! Scan-to-scan registration and deviation metrology for dental meshes.
#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    expect(clippy::float_cmp, reason = "unit tests compare exact values")
)]

/// Surface queries one rayon task takes at least. Smaller splits cost more than they save, and each
/// one lets a waiting worker stack another task on its own.
const MIN_QUERIES_PER_TASK: usize = 256;

mod confidence;
mod deviation;
mod deviation_display;
mod mask;
mod observability;
mod pairs;
mod registration;
mod rigid;
mod sample;
mod search;

pub use deviation::{
    DeviationMap, DeviationSettings, DeviationStats, DeviationSummary, MIN_MEASURED, NO_DATA_COLOR,
    Orientation, PointGroups, RampMode, RampSettings, Unmeasured, Validity, deviation,
    deviation_colors, deviation_stats, deviation_stats_by_corner, deviation_with_points,
    ramp_color, suggested_scale_mm,
};
pub use deviation_display::{
    DISPLAY_PASSES, display_map, display_map_cancellable, display_map_from_points,
};
pub use mask::{EXCLUDED, INCLUDED, MaskEdit, apply_brush, invert, set_all};
pub use observability::{Observability, observability, observability_by_corner};
pub use occluview_geometry::surface::{CancelFlag, Soup, SurfaceHit, SurfaceIndex};
pub use pairs::{FitBounds, FitRejection, MAX_PAIRS, PairFit, fit_pairs};
pub use rigid::Rigid;
pub use sample::bounds_of;
pub use search::{
    AlignmentCandidate, AlignmentInput, AlignmentInputError, AlignmentSearchResult,
    CandidateEvidence, CandidateId, Completion, Confidence, EvidenceReason, FamilyEvidence,
    InputCheck, InputField, MeshInput, Metric, MissingReason, NormalPolicy, PassStatus, PointPair,
    RefinementTermination, RegionPolicy, ResidualSummary, SearchControl, SearchProfile,
    SearchProvenance, SearchSettings, SearchWork, SeedOrigin, search_alignment,
};
