//! Scan-to-scan registration and deviation metrology for dental meshes.
//!
//! [`search_alignment`] returns rigid motions bringing a moving scan onto a
//! fixed one, each with confidence and evidence, assuming no common centre,
//! extent or outline. [`fit_pairs`] fits clicked point pairs and reports every
//! refusal. Neither edits a scene; acceptance is the application's act.
//!
//! A deviation map is each moving vertex's distance to the nearest fixed
//! surface, not a material correspondence. It is one-sided: surface the moving
//! scan never covered is not measured, so a scan with a hole can report a
//! perfect fit, while unreached surface goes to [`Unmeasured`], not into the
//! numbers. It is a lower bound on displacement: tangential motion slides the
//! nearest point instead of separating, so a 0.30 mm rigid offset of a real
//! arch reads 0.14 mm and a cylinder slid along its axis reads 0.0075 mm;
//! symmetry cannot fix that, nor anything derived from surface distance.
//! [`deviation_stats`] with [`observability()`] and the [`Unmeasured`] counts;
//! [`Observability::hidden_displacement_mm`] gives the largest true
//! displacement that could hide behind a reported RMS.
//!
//! Work and summation order are fixed, so completed work is reproducible; a
//! deadline or cancellation can end a search early and says so. Units are mm;
//! authored scale and shear stay in the immutable input view and are never
//! fitted away.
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
