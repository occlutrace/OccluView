//! Implicit uniform fairing over an area-weighted selected surface.
//!
//! One sparse symmetric system computes shape smoothing; zero-weight vertices
//! hold the boundary. Uniform edge weights depend on tessellation, while the
//! area mass sets the physical scale.

mod contact;
mod job;
mod preconditioner;
mod preserving;
mod system;

pub use contact::{fair_selection_with_constraint, FairingContact, FairingContactStats};
pub(crate) use job::FairingJob;
pub use preserving::fair_selection_preserving;
pub use system::{fair_selection, smoothing_scale_mm, FairingScratch, FairingSurface};
pub(crate) use system::{fair_selection_bounded, FairingSolveBounds};

/// Feature scale as a fraction of the brush radius.
const SMOOTH_SCALE_FRACTION: f64 = 0.35;
/// Diffusion time per call, as a multiple of the squared smoothing scale.
const TIME_PER_SCALE_SQUARED: f64 = 1.0;
/// Factor by which the residual must fall before the solve stops.
const SOLVE_TOLERANCE: f64 = 1e-4;
/// Diagonal-scaled residual threshold in mm; a local settling test, not an
/// error bound.
const SOLVE_SETTLED_MM: f64 = 1.0e-7;
/// Maximum conjugate-gradient iterations per call.
const MAX_SOLVE_STEPS: usize = 192;
/// Floor on a vertex's own area, so a collapsed sliver cannot divide by zero.
const MIN_VERTEX_AREA_MM2: f64 = 1e-9;
