//! Tests for sculpt tool kinds, brush modes, strength curves and detents.

#![expect(
    clippy::float_cmp,
    reason = "Catalog and detent tests compare exact binary float values."
)]
use super::*;

#[test]
fn shift_flips_add_to_remove_and_forces_smooth() {
    assert_eq!(
        SculptToolKind::AddRemove.brush_mode(false, false),
        BrushMode::Add
    );
    assert_eq!(
        SculptToolKind::AddRemove.brush_mode(true, false),
        BrushMode::Remove
    );
    assert_eq!(
        SculptToolKind::AddRemove.brush_mode(true, true),
        BrushMode::Relax
    );
    assert_eq!(
        SculptToolKind::AddRemove.brush_mode(false, true),
        BrushMode::Add
    );
    assert_eq!(
        SculptToolKind::Smooth.brush_mode(true, true),
        BrushMode::Smooth
    );
    // Smooth Shift eases toward the cap; Add/Remove ignore Shift strength.
    assert!((SculptToolKind::Smooth.dab_strength(0.01, true) - 0.029_701).abs() < 1e-6);
    assert!((SculptToolKind::Smooth.dab_strength(0.3, true) - 0.657).abs() < 1e-6);
    assert!((SculptToolKind::Smooth.dab_strength(0.7, true) - 0.973).abs() < 1e-6);
    assert_eq!(SculptToolKind::Smooth.dab_strength(1.0, false), 1.0);
    assert_eq!(SculptToolKind::AddRemove.dab_strength(0.3, false), 0.3);
    assert_eq!(SculptToolKind::AddRemove.dab_strength(0.3, true), 0.3);
}

#[test]
fn brush_strength_is_clamped_to_the_kernel_range() {
    assert_eq!(SculptToolKind::AddRemove.dab_strength(-0.5, false), 0.0);
    assert_eq!(SculptToolKind::AddRemove.dab_strength(1.5, false), 1.0);
    assert_eq!(SculptToolKind::Smooth.dab_strength(2.0, true), 1.0);
}

#[test]
fn sculpt_controls_use_the_donor_catalog_defaults_and_physical_ranges() {
    assert_eq!(SculptTip::Ball.default_radius_mm(), 0.75);
    assert_eq!(SculptTip::Knife.default_radius_mm(), 0.5);
    assert_eq!(SculptTip::Cylinder.default_radius_mm(), 0.5);
    assert_eq!(SculptTip::Ball.radius_range_mm(), (0.25, 4.0));
    assert_eq!(SculptTip::Knife.radius_range_mm(), (0.25, 2.5));
    assert_eq!(SculptTip::Cylinder.radius_range_mm(), (0.25, 2.0));
    assert_eq!(SculptToolKind::AddRemove.default_strength(), 0.35);
    assert_eq!(SculptToolKind::Smooth.default_strength(), 0.15);
    assert_eq!(SculptToolKind::AddRemove.strength_range(), (0.05, 1.0));
    assert_eq!(SculptToolKind::Smooth.strength_range(), (0.01, 1.0));
}

#[test]
fn brush_wheel_detents_follow_donor_ratios_and_slider_quantization() {
    assert_eq!(SculptToolKind::AddRemove.step_strength(0.35, 1.0), 0.45);
    assert_eq!(SculptToolKind::AddRemove.step_strength(0.35, -1.0), 0.25);
    assert_eq!(SculptToolKind::Smooth.step_strength(0.15, 1.0), 0.2);
    assert_eq!(SculptToolKind::Smooth.step_strength(0.15, -1.0), 0.12);
    assert_eq!(SculptTip::Ball.step_radius_mm(0.75, 1.0), 0.9);
    assert_eq!(SculptTip::Ball.step_radius_mm(0.75, -1.0), 0.65);
    assert_eq!(SculptTip::Knife.step_radius_mm(2.5, 1.0), 2.5);
    assert_eq!(SculptTip::Cylinder.step_radius_mm(0.25, -1.0), 0.25);
}

#[test]
fn a_non_finite_brush_value_steps_from_the_default() {
    assert_eq!(SculptToolKind::AddRemove.step_strength(f32::NAN, 1.0), 0.45);
    assert_eq!(
        SculptToolKind::Smooth.step_strength(f32::INFINITY, -1.0),
        0.12
    );
}

#[test]
fn brush_detents_clamp_before_stepping() {
    assert_eq!(SculptToolKind::AddRemove.step_strength(2.0, 1.0), 1.0);
    assert_eq!(SculptToolKind::AddRemove.step_strength(-2.0, -1.0), 0.05);
}

#[test]
fn every_catalog_tip_has_a_kernel_stamp() {
    for tip in SculptTip::ALL {
        let stamp = occluview_sculpt::TipStamp::from_u32(tip.kernel_stamp())
            .expect("every catalog tip must decode in the kernel");
        assert_eq!(stamp as u32, tip.kernel_stamp());
    }
}

#[test]
fn every_catalog_tip_decodes_to_the_matching_kernel_tip() {
    for (tip, expected) in [
        (SculptTip::Ball, occluview_sculpt::TipStamp::Ball),
        (SculptTip::Knife, occluview_sculpt::TipStamp::Knife),
        (SculptTip::Cylinder, occluview_sculpt::TipStamp::Cylinder),
    ] {
        assert_eq!(
            occluview_sculpt::TipStamp::from_u32(tip.kernel_stamp()),
            Some(expected)
        );
    }
}
