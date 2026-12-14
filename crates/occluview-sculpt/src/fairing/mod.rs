//! Implicit fairing over a selected surface. Weights in `0..=1` scale each displacement.

mod contact;
mod job;
mod preconditioner;
mod preserving;
mod system;

pub use contact::{fair_selection_with_constraint, FairingContact, FairingContactStats};
pub use preserving::fair_selection_preserving;
pub use system::{fair_selection, smoothing_scale_mm, FairingScratch, FairingSurface};

/// Smoothing scale as a fraction of the brush radius.
const SMOOTH_SCALE_FRACTION: f64 = 0.35;

/// Implicit-diffusion time per squared detail size; solve time is this times `feature_size_mm` squared.
const TIME_PER_SCALE_SQUARED: f64 = 1.0;

/// Relative residual tolerance for CG; squared residual target is this squared times the start.
const SOLVE_TOLERANCE: f64 = 1e-4;

/// Settlement threshold in mm for the scaled residual and the largest projected step.
const SOLVE_SETTLED_MM: f64 = 1.0e-7;

/// Cap on CG iterations per solve, outer contact passes, and each projected CG call.
const MAX_SOLVE_STEPS: usize = 192;

/// Floor on the vertex area in square millimeters used as the mass diagonal.
const MIN_VERTEX_AREA_MM2: f64 = 1e-9;
