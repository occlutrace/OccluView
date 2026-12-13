//! Scan-to-scan registration and deviation metrology for dental meshes.
//!
//! [`search_alignment`] and [`fit_pairs`] return motions; neither edits a scene.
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
mod search_result;

pub use deviation::{
    deviation, deviation_colors, deviation_stats, ramp_color, suggested_scale_mm, DeviationMap,
    DeviationSettings, DeviationStats, DeviationSummary, Orientation, RampMode, RampSettings,
    Unmeasured, Validity, MIN_MEASURED, NO_DATA_COLOR,
};
pub use deviation_display::{display_map, display_map_cancellable, DISPLAY_PASSES};
pub use mask::{apply_brush, eligible_region, invert, set_all, MaskEdit, EXCLUDED, INCLUDED};
pub use observability::{observability, Observability};
pub use occluview_geometry::surface::{CancelFlag, Soup, SurfaceHit, SurfaceIndex};
pub use pairs::{fit_pairs, FitBounds, FitRejection, PairFit, MAX_PAIRS};
pub use rigid::Rigid;
pub use sample::bounds_of;
pub use search::search_alignment;
pub use search_control::SearchControl;
pub use search_result::*;
