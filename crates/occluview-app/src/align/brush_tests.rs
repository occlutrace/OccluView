use super::{
    AlignBrush, BrushTarget, DEFAULT_AUTO_RADIUS_MM, DEFAULT_RADIUS_MM, MAX_RADIUS_MM,
    MIN_RADIUS_MM,
};
use crate::align::markings::AlignSide;

#[test]
fn a_new_brush_is_closed_at_a_usable_size_and_aims_both_scans() {
    let brush = AlignBrush::default();
    assert!(!brush.is_armed());
    assert!(!brush.is_inverse());
    assert!((brush.radius_mm() - DEFAULT_RADIUS_MM).abs() < f32::EPSILON);
    assert!((brush.auto_radius_mm() - DEFAULT_AUTO_RADIUS_MM).abs() < f32::EPSILON);
    assert_eq!(
        brush.target(),
        BrushTarget::Both,
        "a fresh brush marks the pair, not one arbitrary scan of it"
    );
}

#[test]
fn a_fresh_brush_commands_both_scans() {
    let brush = AlignBrush::default();
    assert_eq!(brush.target(), BrushTarget::Both);
    assert_eq!(brush.target().sides().len(), 2);
}

#[test]
fn both_covers_the_pair_and_a_named_target_covers_one_side() {
    assert_eq!(BrushTarget::Both.sides(), &AlignSide::BOTH);
    assert_eq!(BrushTarget::Moving.sides(), &[AlignSide::Moving]);
    assert_eq!(BrushTarget::Fixed.sides(), &[AlignSide::Fixed]);
    assert_eq!(BrushTarget::ALL.len(), 3);
}

#[test]
fn every_radius_is_clamped_to_a_size_a_hand_can_aim() {
    let mut brush = AlignBrush::default();
    brush.set_radius_mm(0.0);
    assert!((brush.radius_mm() - MIN_RADIUS_MM).abs() < f32::EPSILON);
    brush.set_radius_mm(1_000.0);
    assert!((brush.radius_mm() - MAX_RADIUS_MM).abs() < f32::EPSILON);
    brush.set_auto_radius_mm(0.0);
    assert!((brush.auto_radius_mm() - MIN_RADIUS_MM).abs() < f32::EPSILON);
    brush.set_auto_radius_mm(1_000.0);
    assert!((brush.auto_radius_mm() - MAX_RADIUS_MM).abs() < f32::EPSILON);
}

#[test]
fn a_broken_radius_falls_back_instead_of_poisoning_the_brush() {
    let mut brush = AlignBrush::default();
    brush.set_radius_mm(f32::NAN);
    brush.set_auto_radius_mm(f32::NAN);
    assert!((brush.radius_mm() - DEFAULT_RADIUS_MM).abs() < f32::EPSILON);
    assert!((brush.auto_radius_mm() - DEFAULT_AUTO_RADIUS_MM).abs() < f32::EPSILON);
}

#[test]
fn shift_inverses_the_brush_whichever_way_it_is_already_set() {
    let mut brush = AlignBrush::default();
    assert!(!brush.erases(false), "a plain stroke marks");
    assert!(brush.erases(true), "Shift clears");
    brush.set_inverse(true);
    assert!(brush.erases(false), "inverse makes a plain stroke clear");
    assert!(!brush.erases(true), "Shift inverses the inverse");
}

#[test]
fn the_wheel_resizes_within_the_same_limits_as_the_slider() {
    let mut brush = AlignBrush::default();
    brush.nudge_radius(4.0);
    assert!(brush.radius_mm() > DEFAULT_RADIUS_MM);
    brush.nudge_radius(-1_000.0);
    assert!((brush.radius_mm() - MIN_RADIUS_MM).abs() < f32::EPSILON);
    brush.nudge_radius(10_000.0);
    assert!((brush.radius_mm() - MAX_RADIUS_MM).abs() < f32::EPSILON);
    brush.nudge_radius(f32::NAN);
    assert!(brush.radius_mm().is_finite());
}

#[test]
fn mesh_selection_is_explicit_and_survives_role_swaps_by_physical_mesh() {
    let mut brush = AlignBrush::default();
    brush.set_target(BrushTarget::Fixed);
    assert_eq!(brush.target(), BrushTarget::Fixed);
    brush.swap_target();
    assert_eq!(brush.target(), BrushTarget::Moving);
    // Both names no physical mesh, so a role swap has nothing to follow.
    brush.set_target(BrushTarget::Both);
    brush.swap_target();
    assert_eq!(brush.target(), BrushTarget::Both);
    brush.set_target(BrushTarget::Moving);
    brush.reset_target();
    assert_eq!(brush.target(), BrushTarget::Both);
}
