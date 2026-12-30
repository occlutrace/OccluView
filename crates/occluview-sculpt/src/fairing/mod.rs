//! Implicit fairing over a selected surface. Weights in `0..=1` scale each displacement.

mod contact;
mod height;
mod intrinsic;
mod job;
mod preconditioner;
mod system;

pub use contact::{
    FairingContact, FairingContactRequest, FairingContactStats, fair_selection_with_constraint,
};
pub use height::{HeightFairingScratch, smooth_height_field};
pub use intrinsic::IntrinsicOperator;
pub use system::{FairingScratch, FairingSurface, fair_selection, smoothing_scale_mm};

/// Smoothing scale as a fraction of the brush radius.
const SMOOTH_SCALE_FRACTION: f64 = 0.140;

/// Time per squared `feature_size_mm`; solve time is this times its square.
const TIME_PER_SCALE_SQUARED: f64 = 1.0;

const SOLVE_TOLERANCE: f64 = 1e-4;

const SOLVE_SETTLED_MM: f64 = 1.0e-7;

const MAX_SOLVE_STEPS: usize = 192;

const MIN_VERTEX_AREA_MM2: f64 = 1e-9;
