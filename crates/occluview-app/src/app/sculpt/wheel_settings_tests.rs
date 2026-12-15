#![allow(clippy::float_cmp)]

use eframe::egui;

use crate::app::workspace::id::SceneKey;
use crate::mesh_editor::overlay;
use crate::sculpt::tool::{SculptTip, SculptToolKind};

fn wheel_input(modifiers: egui::Modifiers, delta: egui::Vec2) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        events: vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta,
                phase: egui::TouchPhase::Move,
                modifiers,
            },
        ],
        ..Default::default()
    }
}

fn line_wheel_input(modifiers: egui::Modifiers, delta: egui::Vec2) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        events: vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta,
                phase: egui::TouchPhase::Move,
                modifiers,
            },
        ],
        ..Default::default()
    }
}

#[test]
fn sculpt_wheel_uses_ratio_detents_and_ctrl_wins_over_shift() {
    let ctx = egui::Context::default();
    overlay::set_sculpt_radius_mm(
        &ctx,
        SceneKey::INITIAL,
        SculptTip::Ball,
        0.75,
    );
    overlay::set_sculpt_strength(
        &ctx,
        SceneKey::INITIAL,
        SculptToolKind::AddRemove,
        0.35,
    );
    let ctrl_shift = egui::Modifiers {
        ctrl: true,
        command: false,
        shift: true,
        ..Default::default()
    };

    let mut changed = false;
    ctx.run_ui(wheel_input(ctrl_shift, egui::vec2(0.0, 50.0)), |ui| {
        changed = super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        );
    })
    .drop_without_applying_deltas();
    assert!(changed);
    assert_eq!(
        overlay::sculpt_strength(
            &ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.45,
        "Ctrl+wheel multiplies by 1.3 and snaps to the 0.05 catalog step"
    );
    assert_eq!(
        overlay::sculpt_radius_mm(
            &ctx,
            SceneKey::INITIAL,
            SculptTip::Ball
        ),
        0.75,
        "Ctrl wins when Ctrl and Shift are both held"
    );

    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    ctx.run_ui(wheel_input(shift, egui::vec2(0.0, 50.0)), |ui| {
        changed = super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        );
    })
    .drop_without_applying_deltas();
    assert!(changed);
    assert_eq!(
        overlay::sculpt_radius_mm(
            &ctx,
            SceneKey::INITIAL,
            SculptTip::Ball
        ),
        0.9
    );
    assert_eq!(
        overlay::sculpt_strength(
            &ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.45
    );

    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        },
        |ui| {
            changed = super::wheel::apply_sculpt_wheel_settings(
                ui.ctx(),
                SceneKey::INITIAL,
                Some(SculptToolKind::AddRemove),
            );
        },
    )
    .drop_without_applying_deltas();
    assert!(!changed, "consumed wheel input must not replay next frame");
}

#[test]
fn precision_wheel_accumulates_pixels_and_line_events_each_make_a_notch() {
    let ctx = egui::Context::default();
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    overlay::set_sculpt_strength(
        &ctx,
        SceneKey::INITIAL,
        SculptToolKind::AddRemove,
        0.35,
    );

    let mut consumed = false;
    ctx.run_ui(wheel_input(ctrl, egui::vec2(0.0, 20.0)), |ui| {
        consumed = super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        );
    })
    .drop_without_applying_deltas();
    assert!(consumed, "the modified wheel remains owned below one notch");
    assert_eq!(
        overlay::sculpt_strength(
            &ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.35
    );

    ctx.run_ui(wheel_input(ctrl, egui::vec2(0.0, 20.0)), |ui| {
        consumed = super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        );
    })
    .drop_without_applying_deltas();
    assert!(consumed);
    assert_eq!(
        overlay::sculpt_strength(
            &ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.45,
        "40 px of continuous precision scrolling is one donor notch"
    );

    let line_wheel = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        events: vec![
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                modifiers: ctrl,
            },
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                modifiers: ctrl,
            },
        ],
        ..Default::default()
    };
    ctx.run_ui(line_wheel, |ui| {
        consumed = super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        );
    })
    .drop_without_applying_deltas();
    assert!(consumed);
    assert_eq!(
        overlay::sculpt_strength(
            &ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.8,
        "each line-unit event is one notch, including multiple events in one frame"
    );
}

#[test]
#[allow(clippy::float_cmp, reason = "Catalog strength values are exact decimals.")]
fn a_paused_gesture_drops_partial_wheel_travel() {
    let ctx = egui::Context::default();
    let scene_key = SceneKey::INITIAL;
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    overlay::set_sculpt_strength(
        &ctx,
        scene_key,
        SculptToolKind::AddRemove,
        0.35,
    );
    let run_frame = |time: f64| {
        let mut input = wheel_input(ctrl, egui::vec2(0.0, 20.0));
        input.time = Some(time);
        ctx.run_ui(input, |ui| {
            let _ = super::wheel::apply_sculpt_wheel_settings(
                ui.ctx(),
                scene_key,
                Some(SculptToolKind::AddRemove),
            );
        })
        .drop_without_applying_deltas();
    };
    run_frame(0.0);
    run_frame(1.0);
    assert_eq!(
        overlay::sculpt_strength(&ctx, scene_key, SculptToolKind::AddRemove),
        0.35,
        "a pause longer than the gesture gap must drop the partial notch"
    );
    run_frame(1.1);
    assert_eq!(
        overlay::sculpt_strength(&ctx, scene_key, SculptToolKind::AddRemove),
        0.45,
        "travel after the pause must start a fresh notch"
    );
}

#[test]
fn modified_wheel_is_owned_and_applied_once_across_discard_passes() {
    let ctx = egui::Context::default();
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    overlay::set_sculpt_strength(
        &ctx,
        SceneKey::INITIAL,
        SculptToolKind::AddRemove,
        0.35,
    );

    let mut pass_ownership = Vec::new();
    let output = ctx.run_ui(line_wheel_input(ctrl, egui::vec2(0.0, 1.0)), |ui| {
        pass_ownership.push(super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        ));
        if ui.ctx().current_pass_index() == 0 {
            ui.ctx()
                .request_discard("exercise sculpt wheel multipass ownership");
        }
    });
    assert_eq!(output.platform_output.num_completed_passes, 2);
    assert_eq!(pass_ownership, [true, true]);
    assert_eq!(
        overlay::sculpt_strength(
            &ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.45,
        "one line event applies one detent even when egui repeats the UI pass"
    );
    output.drop_without_applying_deltas();

    let point_ctx = egui::Context::default();
    overlay::set_sculpt_strength(
        &point_ctx,
        SceneKey::INITIAL,
        SculptToolKind::AddRemove,
        0.35,
    );
    let mut point_ownership = Vec::new();
    let output = point_ctx.run_ui(wheel_input(ctrl, egui::vec2(0.0, 20.0)), |ui| {
        point_ownership.push(super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        ));
        if ui.ctx().current_pass_index() == 0 {
            ui.ctx()
                .request_discard("exercise precision wheel multipass ownership");
        }
    });
    assert_eq!(output.platform_output.num_completed_passes, 2);
    assert_eq!(point_ownership, [true, true]);
    assert_eq!(
        overlay::sculpt_strength(
            &point_ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.35,
        "20 points count once in the frame, not twice toward the 40 point notch"
    );
    output.drop_without_applying_deltas();

    point_ctx
        .run_ui(wheel_input(ctrl, egui::vec2(0.0, 20.0)), |ui| {
            let _ = super::wheel::apply_sculpt_wheel_settings(
                ui.ctx(),
                SceneKey::INITIAL,
                Some(SculptToolKind::AddRemove),
            );
        })
        .drop_without_applying_deltas();
    assert_eq!(
        overlay::sculpt_strength(
            &point_ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.45,
        "20 points from a later frame combine with the retained 20 point remainder"
    );
}

#[test]
fn busy_modified_wheel_remains_owned_if_finish_drains_before_next_pass() {
    let ctx = egui::Context::default();
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    overlay::set_sculpt_strength(
        &ctx,
        SceneKey::INITIAL,
        SculptToolKind::AddRemove,
        0.35,
    );

    let mut pass_ownership = Vec::new();
    let output = ctx.run_ui(line_wheel_input(ctrl, egui::vec2(0.0, 1.0)), |ui| {
        if ui.ctx().current_pass_index() == 0 {
            // This is the released-but-busy Finish branch in the viewport.
            pass_ownership.push(super::wheel::claim_modified_sculpt_wheel(
                ui.ctx(),
                SceneKey::INITIAL,
            ));
            ui.ctx()
                .request_discard("exercise Finish draining during wheel multipass");
        } else {
            // A replayed event consumed while Finish was busy must not edit the brush.
            pass_ownership.push(super::wheel::apply_sculpt_wheel_settings(
                ui.ctx(),
                SceneKey::INITIAL,
                Some(SculptToolKind::AddRemove),
            ));
        }
    });
    assert_eq!(output.platform_output.num_completed_passes, 2);
    assert_eq!(pass_ownership, [true, true]);
    assert_eq!(
        overlay::sculpt_strength(
            &ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.35,
        "a wheel event consumed while Finish is busy does not apply if idle on replay"
    );
    output.drop_without_applying_deltas();

    ctx.run_ui(line_wheel_input(ctrl, egui::vec2(0.0, 1.0)), |ui| {
        let _ = super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        );
    })
    .drop_without_applying_deltas();
    assert_eq!(
        overlay::sculpt_strength(
            &ctx,
            SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        0.45,
        "the next frame remains available for one real detent"
    );
}

#[test]
fn unmodified_wheel_is_not_claimed_and_horizontal_travel_accumulates() {
    let ctx = egui::Context::default();
    let scene_key = SceneKey::INITIAL;
    overlay::set_sculpt_strength(
        &ctx,
        scene_key,
        SculptToolKind::AddRemove,
        0.35,
    );

    let mut claimed = true;
    ctx.run_ui(
        wheel_input(egui::Modifiers::NONE, egui::vec2(0.0, 50.0)),
        |ui| {
            claimed = super::wheel::apply_sculpt_wheel_settings(
                ui.ctx(),
                scene_key,
                Some(SculptToolKind::AddRemove),
            );
        },
    )
    .drop_without_applying_deltas();
    assert!(!claimed, "an unmodified wheel is not claimed");
    assert_eq!(
        overlay::sculpt_strength(&ctx, scene_key, SculptToolKind::AddRemove),
        0.35
    );

    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    for _ in 0..2 {
        let mut claimed = false;
        ctx.run_ui(wheel_input(ctrl, egui::vec2(20.0, 0.0)), |ui| {
            claimed = super::wheel::apply_sculpt_wheel_settings(
                ui.ctx(),
                scene_key,
                Some(SculptToolKind::AddRemove),
            );
        })
        .drop_without_applying_deltas();
        assert!(claimed, "the modified horizontal wheel is claimed");
    }
    assert_eq!(
        overlay::sculpt_strength(&ctx, scene_key, SculptToolKind::AddRemove),
        0.45,
        "horizontal travel uses delta.x when delta.y is zero"
    );
}

#[test]
fn a_non_finite_wheel_delta_does_not_step_the_brush() {
    let ctx = egui::Context::default();
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    overlay::set_sculpt_strength(
        &ctx,
        SceneKey::INITIAL,
        SculptToolKind::AddRemove,
        0.35,
    );
    for delta in [f32::NAN, f32::NEG_INFINITY, f32::INFINITY] {
        let mut claimed = false;
        ctx.run_ui(wheel_input(ctrl, egui::vec2(0.0, delta)), |ui| {
            claimed = super::wheel::apply_sculpt_wheel_settings(
                ui.ctx(),
                SceneKey::INITIAL,
                Some(SculptToolKind::AddRemove),
            );
        })
        .drop_without_applying_deltas();
        assert!(claimed, "a non-finite wheel frame stays claimed");
    }
    assert_eq!(
        overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        0.35,
        "a non-finite wheel delta must not step the brush"
    );
}

#[test]
fn a_zero_delta_modified_wheel_is_claimed_without_stepping_the_brush() {
    let ctx = egui::Context::default();
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    overlay::set_sculpt_strength(
        &ctx,
        SceneKey::INITIAL,
        SculptToolKind::AddRemove,
        0.35,
    );
    let mut claimed = false;
    ctx.run_ui(wheel_input(ctrl, egui::vec2(0.0, 0.0)), |ui| {
        claimed = super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        );
    })
    .drop_without_applying_deltas();
    assert!(claimed, "a zero-delta modified wheel still claims the frame");
    assert_eq!(
        overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        0.35,
        "a zero-delta wheel must not step the brush"
    );
}

#[test]
fn negative_wheel_notches_step_strength_and_radius_down() {
    let ctx = egui::Context::default();
    overlay::set_sculpt_strength(
        &ctx,
        SceneKey::INITIAL,
        SculptToolKind::AddRemove,
        0.35,
    );
    overlay::set_sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Ball, 0.75);
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    let mut claimed = false;
    ctx.run_ui(wheel_input(ctrl, egui::vec2(0.0, -50.0)), |ui| {
        claimed = super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        );
    })
    .drop_without_applying_deltas();
    assert!(claimed, "a negative Ctrl notch stays claimed");
    assert_eq!(
        overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        0.25,
        "a negative Ctrl notch steps strength down"
    );

    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    claimed = false;
    ctx.run_ui(wheel_input(shift, egui::vec2(0.0, -50.0)), |ui| {
        claimed = super::wheel::apply_sculpt_wheel_settings(
            ui.ctx(),
            SceneKey::INITIAL,
            Some(SculptToolKind::AddRemove),
        );
    })
    .drop_without_applying_deltas();
    assert!(claimed, "a negative Shift notch stays claimed");
    assert_eq!(
        overlay::sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Ball),
        0.65,
        "a negative Shift notch steps radius down"
    );
}
