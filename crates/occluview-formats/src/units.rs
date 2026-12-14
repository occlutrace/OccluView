//! Import units: the initial [`UnitInterpretation`] per [`FormatKind`], and an advisory
//! glTF scale suggestion. glTF stays ambiguous so the operator confirms the factor.

use crate::probe::FormatKind;
pub use occluview_core::units::UnitInterpretation;

/// Import-unit policy for `kind`; assumed millimeters, except glTF which stays ambiguous.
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

/// Advisory scale suggestion for an ambiguous glTF import.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GlbScaleRecommendation {
    /// The extents read as meters; multiplying by 1000 is suggested.
    MetersToMillimeters,
    /// The extents already read as millimeters; no scaling is suggested.
    KeepAsMillimeters,
    /// The extents do not decide; the operator picks the factor.
    Unclear,
}

/// Suggest a glTF scale from the largest raw bounding-box extent, in file units.
/// Non-positive, non-finite and mid-band extents are [`GlbScaleRecommendation::Unclear`].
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
