//! Scan-to-scan registration and deviation metrology for dental meshes.
//!
//! [`search_alignment`] searches for rigid corrections and returns candidates
//! with their evidence; [`fit_pairs`] fits one correction from clicked point
//! pairs. Neither function edits a scene.
//!
//! [`deviation`] compares every unmasked moving vertex with the nearest fixed
//! triangle in millimeters and records why a vertex has no value; [`Orientation`]
//! sets the sign. The closest-surface residual is one-sided: tangential motion
//! and missing coverage hide displacement. Read the statistics together with
//! [`observability`], the unmeasured counts in [`DeviationStats`] and the
//! per-vertex [`Validity`] before treating a small deviation as agreement.
//!
//! Geometry is borrowed in the caller's authored frame. Only the exclusion mask
//! is written. A [`CancelFlag`] ends long passes early; a cancelled [`deviation`]
//! pass still returns a full map, with [`Validity::OutOfReach`] where cancellation
//! stopped measurement.
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::float_cmp))]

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
mod search_control;
mod search_input;
mod search_result;

pub use deviation::{
    deviation, deviation_colors, deviation_stats, ramp_color, suggested_scale_mm, DeviationMap,
    DeviationSettings, DeviationStats, DeviationSummary, Orientation, RampMode, RampSettings,
    Unmeasured, Validity, MIN_MEASURED, NO_DATA_COLOR,
};
pub use deviation_display::{display_map, display_map_cancellable, DISPLAY_PASSES};
pub use mask::{apply_brush, invert, set_all, MaskEdit, EXCLUDED, INCLUDED};
pub use observability::{observability, Observability};
pub use occluview_geometry::surface::{CancelFlag, Soup, SurfaceHit, SurfaceIndex};
pub use pairs::{fit_pairs, FitBounds, FitRejection, PairFit, MAX_PAIRS};
pub use rigid::Rigid;
pub use sample::bounds_of;
pub use search::search_alignment;
pub use search_control::SearchControl;
pub use search_input::{
    AlignmentInput, AlignmentInputError, InputField, MeshInput, NormalPolicy, PointPair,
    RegionPolicy, SearchProfile, SearchSettings,
};
pub use search_result::{
    AlignmentCandidate, AlignmentSearchResult, CandidateEvidence, CandidateId, Completion,
    Confidence, EvidenceReason, FamilyEvidence, InputCheck, Metric, MissingReason,
    RefinementTermination, ResidualSummary, SearchProvenance, SearchWork, SeedOrigin,
};
