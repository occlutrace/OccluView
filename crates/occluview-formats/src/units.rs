//! Import units: the initial [`UnitInterpretation`] per [`FormatKind`], and an
//! advisory scale suggestion for glTF.
//!
//! Unitless formats are assumed millimeters and are not scaled. glTF is marked
//! ambiguous and kept unscaled; the operator confirms the final factor.
//! [`recommend_glb_scale`] only reports which reading fits the extent.

use crate::probe::FormatKind;
pub use occluview_core::units::UnitInterpretation;

/// Import-unit policy for `kind`; unitless formats are assumed millimeters and glTF stays ambiguous.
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

/// Scale suggestion from the raw largest bounding-box extent, in file units:
/// below 1.0 reads as meters; above 10.0 reads as millimeters.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GlbScaleRecommendation {
    /// Extent under 1.0 suggests meters; scale by 1000 to reach millimeters.
    MetersToMillimeters,
    /// Extent over 10.0 already reads as millimeters; keep the values.
    KeepAsMillimeters,
    /// Extent from 1.0 through 10.0, or non-positive or non-finite, so either reading fits.
    Unclear,
}

/// Suggest a glTF scale from the largest raw bounding-box extent, in file units.
///
/// An extent below 1.0 recommends meters, above 10.0 millimeters; the 1.0 through
/// 10.0 band, zero, negative, and non-finite extents return
/// [`GlbScaleRecommendation::Unclear`].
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
