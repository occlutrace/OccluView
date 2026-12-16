//! Surface sculpting kernel: `f32` millimeters in, `f64` geometry; no UI, renderer or file format.
#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::panic))]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_lossless,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::neg_cmp_op_on_partial_ord,
    reason = "casts are range-bounded by callers; exact float and negated partial-order comparisons are intentional"
)]
#![allow(
    clippy::wildcard_imports,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::type_complexity,
    reason = "the math kernel favors compact names, test wildcard imports and inline result types"
)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "tests assert with unwraps and panics on mismatched fixtures"
    )
)]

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
    FairingContact, FairingContactRequest, FairingContactStats, FairingScratch, FairingSurface,
    fair_selection, fair_selection_preserving, fair_selection_with_constraint, smoothing_scale_mm,
};
pub use flatten::{FlattenPlane, FlattenSurface, flatten_displacement};
pub use knot::{KNOT_TANGENT_SHARE, KnotSurface, clamp_dab_displacement};
pub use occluview_geometry::{
    CYLINDER_PLATEAU, KNIFE_CROSS_RADIUS_SHARE, TipStamp, ball_weight, cylinder_weight,
    knife_weight, stamp_weight,
};
pub use remesh_policy::{RemeshPolicy, TopologyRevision};
pub use respace::{RESPACE_GAIN, RespaceSurface, tangential_respace_target};
pub use sculpt_session::{
    BrushMode, BrushStep, DWELL_FULL_DOSE_MS, Dab, SculptRayConstraints, SculptSession,
    StrokePathResult, StrokeRecord, TopoJournal, TopoSlice, tip_dab_spacing_mm,
};
pub use shape_preserve::{DEFAULT_PRESERVE_RINGS, preserve_alpha};
pub use surface_topology::{SculptInputError, SurfacePoint, SurfaceTopology};
pub use tip_stamp::segment_stamp_weight;

/// Triangle quality: 1 for equilateral, 0 for degenerate.
#[must_use]
pub fn triangle_quality_3d(a: DVec3, b: DVec3, c: DVec3) -> f64 {
    if !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return 0.0;
    }
    let ab = (b - a).length();
    let bc = (c - b).length();
    let ca = (a - c).length();
    let area = (b - a).cross(c - a).length() / 2.0;
    let denom = ab * ab + bc * bc + ca * ca;
    let quality = 4.0 * 3.0f64.sqrt() * area / denom;
    if denom <= 1e-18 || !quality.is_finite() {
        0.0
    } else {
        quality.clamp(0.0, 1.0)
    }
}

/// Split-child quality floor, capped by the parent's quality.
pub const SLIVER_QUALITY_FLOOR: f64 = 0.25;

#[cfg(test)]
mod tests {
    use super::triangle_quality_3d;
    use glam::DVec3;

    #[test]
    fn triangle_quality_is_zero_for_non_finite_or_overflowing_points() {
        let equilateral = DVec3::new(0.5, 0.75_f64.sqrt(), 0.0);
        assert!(triangle_quality_3d(DVec3::ZERO, DVec3::X, equilateral) > 0.999);
        assert_eq!(
            triangle_quality_3d(DVec3::new(f64::NAN, 0.0, 0.0), DVec3::X, DVec3::Y),
            0.0
        );
        assert_eq!(
            triangle_quality_3d(DVec3::ZERO, DVec3::splat(f64::MAX), DVec3::splat(0.5)),
            0.0
        );
    }
}
