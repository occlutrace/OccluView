//! Modifier capture tests: active move modifier state and retained samples across a path break.

use eframe::egui;

use crate::sculpt::tool::SculptToolKind;

use super::super::drain_sculpt_worker;
use super::super::test_support::{
    active_smooth_stroke_fixture, release_primary_button, run_shifted_move_frame,
    saturated_modifier_fixture,
};

#[test]
fn active_move_uses_its_modifier_state_even_when_release_clears_shift_same_frame() {
    let (mut app, ctx, viewport, moved) = active_smooth_stroke_fixture();
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let sampled_strength = run_shifted_move_frame(&mut app, &ctx, viewport, moved, shift);
    assert_eq!(
        sampled_strength,
        Some(SculptToolKind::Smooth.dab_strength(
            std::hint::black_box(SculptToolKind::Smooth.default_strength()),
            true,
        )),
        "the accepted worker ray uses Shift from the move, even though the frame ends unshifted"
    );
    release_primary_button(&mut app, &ctx, viewport, moved);
    assert!(app.workspace.scenes[0].tools.sculpt.stroke.is_none());
    drain_sculpt_worker(&mut app, &ctx, "the worker did not finish the ray");
    assert!(app.ui.app_error.is_none(), "the worker accepted the ray");
}

#[test]
fn saturated_active_input_retains_modifier_samples_across_a_path_break_before_finish() {
    let mut fixture = saturated_modifier_fixture();
    fixture.drive_modifier_burst();
    fixture.assert_retained_modifier_samples();
    fixture.resume_and_drain();
    fixture.assert_worker_modifier_trace();
    assert!(fixture.app.ui.app_error.is_none());
}
