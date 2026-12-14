//! Surface sculpting kernel for dental scan meshes.
//!
//! The crate operates on caller-supplied welded triangle meshes. Positions are stored
//! as `f32` in millimeters and geometry is evaluated in `f64`. A [`sculpt_session`]
//! session applies brush strokes to welded groups and records undo state; the fairing
//! entry points smooth weighted vertex selections, and
//! [`fair_selection_with_constraint`] removes motion blocked by caller-supplied
//! contact. The crate owns no UI, renderer or file format.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::panic))]
// Numeric kernel: f64 geometry crosses the f32 storage boundary, mesh counts and
// indices cross integer width and signedness, exact-zero comparisons detect
// degeneracy, and negated comparisons handle NaN.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_lossless,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::neg_cmp_op_on_partial_ord
)]
// Notation and module style: `use super::*`, short mesh-geometry names, flat
// brush and option records, and their tuple-heavy signatures.
#![allow(
    clippy::wildcard_imports,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::struct_excessive_bools,
    clippy::type_complexity
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic,))]

use glam::DVec3;

mod fairing;
mod flatten;
mod hash;
mod knot;
mod remesh_policy;
mod respace;
pub mod sculpt_session;
mod shape_preserve;
mod surface_topology;
mod tip_stamp;

pub use fairing::{
    fair_selection, fair_selection_preserving, fair_selection_with_constraint, smoothing_scale_mm,
    FairingContact, FairingContactStats, FairingScratch, FairingSurface,
};
pub use flatten::{flatten_displacement, FlattenSurface};
pub use knot::{clamp_dab_displacement, KnotSurface, KNOT_TANGENT_SHARE};
pub use occluview_geometry::{
    ball_weight, cylinder_weight, knife_weight, stamp_weight, TipStamp, CYLINDER_PLATEAU,
    KNIFE_CROSS_RADIUS_SHARE,
};
pub use remesh_policy::{RemeshPolicy, TopologyRevision};
pub use respace::{tangential_respace_target, RespaceSurface, RESPACE_GAIN};
pub use sculpt_session::*;
pub use shape_preserve::{preserve_alpha, DEFAULT_PRESERVE_RINGS};
pub use surface_topology::{SculptInputError, SurfacePoint, SurfaceTopology};
pub use tip_stamp::segment_stamp_weight;

/// Triangle quality: 1 for equilateral, 0 for degenerate.
#[must_use]
pub fn triangle_quality_3d(a: DVec3, b: DVec3, c: DVec3) -> f64 {
    let ab = (b - a).length();
    let bc = (c - b).length();
    let ca = (a - c).length();
    let area = (b - a).cross(c - a).length() / 2.0;
    let denom = ab * ab + bc * bc + ca * ca;
    if denom <= 1e-18 {
        0.0
    } else {
        (4.0 * 3.0f64.sqrt() * area / denom).clamp(0.0, 1.0)
    }
}

/// Split-child quality floor, capped by the parent's quality.
pub const SLIVER_QUALITY_FLOOR: f64 = 0.25;
