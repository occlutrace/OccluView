#![allow(clippy::expect_used, clippy::float_cmp, clippy::panic)]
use super::*;
use glam::{Mat3A, Quat, Vec3, Vec3A};

#[test]
fn toggling_a_tool_arms_it_and_toggling_again_disarms() {
    let mut tool = SculptTool::default();
    tool.toggle(SculptToolKind::AddRemove);
    assert_eq!(tool.armed, Some(SculptToolKind::AddRemove));
    tool.toggle(SculptToolKind::Smooth);
    assert_eq!(tool.armed, Some(SculptToolKind::Smooth));
    tool.toggle(SculptToolKind::Smooth);
    assert_eq!(tool.armed, None);
}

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
    assert!((SculptToolKind::Smooth.dab_strength(0.01, true) - 0.029701).abs() < 1e-6);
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
    assert_eq!(SculptToolKind::Smooth.step_strength(f32::INFINITY, -1.0), 0.12);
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
fn mean_uniform_scale_reads_a_rigid_transform_as_one() {
    let rigid =
        Affine3A::from_rotation_translation(Quat::from_rotation_y(0.7), Vec3::new(3.0, -2.0, 9.0));
    assert!((mean_uniform_scale(&rigid) - 1.0).abs() < 1e-5);
}

#[test]
fn mean_uniform_scale_survives_a_degenerate_transform() {
    assert_eq!(mean_uniform_scale(&Affine3A::from_scale(Vec3::ZERO)), 1.0);
}

#[test]
fn sculpt_accepts_only_a_positive_orthogonal_uniform_scale() {
    let rigid =
        Affine3A::from_rotation_translation(Quat::from_rotation_z(0.4), Vec3::new(1.0, 2.0, 3.0));
    assert!(uniform_scale_factor(&rigid).is_some());
    assert!(uniform_scale_factor(&Affine3A::from_scale(Vec3::new(1.0, 2.0, 1.0))).is_none());
    assert!(uniform_scale_factor(&Affine3A::from_scale(Vec3::new(-1.0, -1.0, -1.0))).is_none());
}

#[test]
fn a_sheared_transform_is_rejected_even_with_equal_axis_lengths() {
    let sheared = Mat3A::from_cols(
        Vec3A::X,
        Vec3A::new(0.5, 0.866_025_4, 0.0),
        Vec3A::Z,
    );
    let transform = Affine3A {
        matrix3: sheared,
        translation: Vec3A::ZERO,
    };
    assert!(uniform_scale_factor(&transform).is_none());
}

#[test]
fn sculpt_accepts_small_positive_uniform_scales() {
    for scale in [0.001_f32, 0.01, 0.1] {
        let transform = Affine3A::from_scale(Vec3::splat(scale));
        let actual = uniform_scale_factor(&transform)
            .expect("a finite positive uniform scale has a valid scalar brush metric");
        assert!((actual - scale).abs() <= f32::EPSILON * scale);
        assert!(transform.inverse().is_finite());
    }
}
