//! Surface sculpting kernel for dental scan meshes.
//!
//! The crate owns the geometry behind an interactive brush: tip stamps
//! (ball, knife, cylinder), the clay/smooth/flatten dab solvers, live remesh,
//! local densification, smoothing and fairing, sparse stroke history, and the
//! mutable [`sculpt_session::SculptSession`] that ties them together. It has no
//! UI, renderer or file-format dependency; callers hand it a triangle mesh in
//! millimetres and read back moved vertices, rewritten faces and a topology
//! journal they can reverse.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::panic))]
// Casts and exact float comparisons are allowed crate-wide: geometry crosses
// the f64/f32 boundary by design, and exact-zero tests detect degeneracy.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_lossless,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::neg_cmp_op_on_partial_ord,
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

/// Triangle quality: 1 for equilateral, 0 for degenerate. Callers that already
/// hold the double area compute it inline from that value.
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

/// Split-child quality floor (1 = equilateral, 0 = degenerate), capped by the
/// parent's quality.
pub const SLIVER_QUALITY_FLOOR: f64 = 0.25;
