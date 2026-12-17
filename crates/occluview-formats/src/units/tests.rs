use occluview_core::units::{SourceUnit, UnitConfidence};

use super::*;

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
