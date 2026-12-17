//! Import units per [`FormatKind`] and an advisory glTF scale suggestion.

pub use occluview_core::units::UnitInterpretation;

use crate::probe::FormatKind;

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
    /// Extents read as meters; scaling by 1000 is suggested.
    MetersToMillimeters,
    /// Extents already read as millimeters.
    KeepAsMillimeters,
    /// Extents do not decide; the operator picks the factor.
    Unclear,
}

/// Suggest a glTF scale from the largest raw extent, in file units: a positive finite extent
/// below 1.0 suggests meters, one above 10.0 suggests millimeters, and every other value,
/// including positive infinity and NaN, returns [`GlbScaleRecommendation::Unclear`].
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
mod tests;
