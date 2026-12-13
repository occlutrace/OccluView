//! Import-unit policy: the scale that brings each format to millimeters.
//!
//! STL, PLY, OBJ and OFF are unitless and read as millimeter numbers; 3MF is
//! mapped to assumed millimeters but has no reader in this build. glTF declares
//! meters but scanner GLBs usually carry millimeter numbers, so the
//! interpretation is [`UnitInterpretation::ambiguous_gltf`] and nothing is
//! scaled silently.
//!
//! [`recommend_glb_scale`] offers a bounding-box interpretation for operator
//! confirmation only; it is never applied without one. The app keeps an
//! unverified marker on the layer until its units are explicitly selected;
//! transient load text does not confirm units.

use crate::probe::FormatKind;
pub use occluview_core::units::UnitInterpretation;

/// Unit interpretation for a detected format.
#[inline]
#[must_use]
pub fn policy_for(kind: FormatKind) -> UnitInterpretation {
    match kind {
        FormatKind::Stl
        | FormatKind::Ply
        | FormatKind::Obj
        | FormatKind::Off
        | FormatKind::Threemf => UnitInterpretation::assumed_millimeters(),
        FormatKind::Gltf => UnitInterpretation::ambiguous_gltf(),
    }
}

/// Bounding-box scale suggestion for an ambiguous GLB layer.
///
/// `max_extent` is the largest bounding-box dimension in raw file units. A full
/// arch spans about 0.05-0.15 m (50-150 mm) and a single crown about 0.01 m
/// (10 mm); a positive extent below 1.0 is treated as meters, above 10.0 as
/// millimeters, and the band between plus any non-positive or non-finite extent
/// is [`GlbScaleRecommendation::Unclear`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GlbScaleRecommendation {
    /// Raw units read as meters: multiply coordinates by 1000.
    MetersToMillimeters,
    /// Raw units read as millimeters: keep coordinates.
    KeepAsMillimeters,
    /// Cannot tell from the bounding box: ask the operator.
    Unclear,
}

/// Suggest a GLB scale from the largest bounding-box dimension in raw file
/// units. Advisory only: callers must not apply the result silently.
#[inline]
#[must_use]
pub fn recommend_glb_scale(max_extent: f32) -> GlbScaleRecommendation {
    if !max_extent.is_finite() || max_extent <= 0.0 {
        return GlbScaleRecommendation::Unclear;
    }
    if max_extent < 1.0 {
        GlbScaleRecommendation::MetersToMillimeters
    } else if max_extent > 10.0 {
        GlbScaleRecommendation::KeepAsMillimeters
    } else {
        GlbScaleRecommendation::Unclear
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use occluview_core::units::{SourceUnit, UnitConfidence};

    #[test]
    fn unitless_formats_assume_millimeters() {
        for kind in [
            FormatKind::Stl,
            FormatKind::Ply,
            FormatKind::Obj,
            FormatKind::Off,
            FormatKind::Threemf,
        ] {
            let policy = policy_for(kind);
            assert_eq!(policy.declared, SourceUnit::Unitless, "{kind:?}");
            assert_eq!(policy.scale_to_mm, 1.0, "{kind:?}");
            assert_eq!(
                policy.confidence,
                UnitConfidence::AssumedMillimeters,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn gltf_stays_ambiguous_without_silent_scaling() {
        let policy = policy_for(FormatKind::Gltf);
        assert_eq!(policy.declared, SourceUnit::Meters);
        assert_eq!(policy.scale_to_mm, 1.0);
        assert_eq!(policy.confidence, UnitConfidence::Ambiguous);
    }

    #[test]
    fn tiny_boxes_recommend_meters() {
        // Full arch in meters (~0.06-0.15) and a single crown (~0.01).
        assert_eq!(
            recommend_glb_scale(0.12),
            GlbScaleRecommendation::MetersToMillimeters
        );
        assert_eq!(
            recommend_glb_scale(0.01),
            GlbScaleRecommendation::MetersToMillimeters
        );
    }

    #[test]
    fn large_boxes_keep_millimeters() {
        // Full arch in millimeters (~50-150) and a single crown (~10+).
        assert_eq!(
            recommend_glb_scale(80.0),
            GlbScaleRecommendation::KeepAsMillimeters
        );
        assert_eq!(
            recommend_glb_scale(10.01),
            GlbScaleRecommendation::KeepAsMillimeters
        );
    }

    #[test]
    fn middle_band_and_degenerate_boxes_stay_unclear() {
        for extent in [0.0, -5.0, f32::NAN, f32::INFINITY, 1.0, 5.0, 10.0] {
            assert_eq!(
                recommend_glb_scale(extent),
                GlbScaleRecommendation::Unclear,
                "extent {extent}"
            );
        }
    }
}
