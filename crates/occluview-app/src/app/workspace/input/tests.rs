//! Workspace input tests: primary and secondary gestures, activation, and pointer routing.

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "Input tests assert fixed transitions with expect, panic and unwrap."
)]

use super::{
    ActivationResult, GestureKind, InputArbiter, PaneTarget, PointerButtons, PointerRoute,
    PressResult, ReleaseResult,
};
use crate::app::workspace::id::{PaneId, SceneKey};

fn target(scene: u64, epoch: u64, pane: u64) -> PaneTarget {
    PaneTarget {
        scene: SceneKey::from_raw_for_test(scene, epoch).unwrap(),
        pane: PaneId::from_raw_for_test(pane).unwrap(),
    }
}

#[test]
fn first_press_on_inactive_pane_consumes_press_motion_and_release() {
    let first = target(1, 1, 1);
    let second = target(2, 2, 2);
    let mut input = InputArbiter::new(first);

    assert_eq!(
        input.primary_pressed(second, GestureKind::SculptStroke),
        PressResult::ActivateOnly(second)
    );
    assert_eq!(input.active(), second);
    assert!(input.capture().is_none());
    assert_eq!(input.route_pointer(Some(first)), PointerRoute::Suppressed);
    input.synchronize_pointer_state(PointerButtons {
        primary: true,
        ..PointerButtons::default()
    });
    assert_eq!(input.route_pointer(Some(second)), PointerRoute::Suppressed);
    assert_eq!(input.primary_released(), ReleaseResult::Suppressed);
    input.synchronize_pointer_state(PointerButtons::default());
    assert!(!input.suppresses_primary());
    assert_eq!(
        input.route_pointer(Some(second)),
        PointerRoute::Target(second)
    );

    assert!(matches!(
        input.primary_pressed(second, GestureKind::SculptStroke),
        PressResult::Begin(_)
    ));
}

#[test]
fn captured_gesture_keeps_owner_and_defers_scene_switch_until_release() {
    let first = target(1, 1, 1);
    let second = target(2, 2, 2);
    let mut input = InputArbiter::new(first);
    let PressResult::Begin(owner) = input.primary_pressed(first, GestureKind::Lasso) else {
        panic!("active pane should start the gesture");
    };

    assert_eq!(
        input.route_pointer(Some(second)),
        PointerRoute::Captured(owner)
    );
    assert_eq!(
        input.request_activation(second),
        ActivationResult::DeferredUntilInputIdle
    );
    assert_eq!(input.active(), first);
    assert_eq!(input.primary_released(), ReleaseResult::Finished(owner));
    assert_eq!(input.active(), second);
}

#[test]
fn escape_consumes_the_release_of_a_cancelled_press() {
    let first = target(1, 1, 1);
    let mut input = InputArbiter::new(first);
    assert!(matches!(
        input.primary_pressed(first, GestureKind::CameraOrbit),
        PressResult::Begin(_)
    ));
    assert!(
        input
            .escape(PointerButtons {
                primary: true,
                ..PointerButtons::default()
            })
            .is_some()
    );
    assert_eq!(input.route_pointer(Some(first)), PointerRoute::Suppressed);
    assert_eq!(input.primary_released(), ReleaseResult::Suppressed);
    assert!(input.capture().is_none());
}

#[test]
fn safe_camera_gesture_activates_and_starts_on_hovered_pane() {
    let first = target(1, 1, 1);
    let second = target(2, 2, 2);
    let mut input = InputArbiter::new(first);
    assert!(matches!(
        input.begin_camera_gesture(second, GestureKind::CameraPan),
        PressResult::Begin(owner) if owner.target == second
    ));
    assert_eq!(input.active(), second);
    assert!(input.focus_lost(PointerButtons::default()).is_some());
    assert_eq!(input.route_pointer(Some(first)), PointerRoute::Suppressed);
    input.focus_gained(PointerButtons::default());
    assert_eq!(
        input.activate_under_pointer(first),
        ActivationResult::Activated
    );
}

#[test]
fn focus_loss_returns_owner_and_consumes_a_press_held_on_return() {
    let first = target(1, 1, 1);
    let mut input = InputArbiter::new(first);
    let PressResult::Begin(owner) = input.primary_pressed(first, GestureKind::SculptStroke) else {
        panic!("the focused active pane should own the stroke");
    };

    assert_eq!(
        input.focus_lost(PointerButtons {
            primary: true,
            ..PointerButtons::default()
        }),
        Some(owner)
    );
    assert_eq!(input.capture(), None);
    assert_eq!(input.route_pointer(Some(first)), PointerRoute::Suppressed);

    input.focus_gained(PointerButtons {
        primary: true,
        ..PointerButtons::default()
    });
    assert_eq!(
        input.primary_pressed(first, GestureKind::SculptStroke),
        PressResult::Suppressed
    );
    assert_eq!(input.primary_released(), ReleaseResult::Suppressed);
    input.synchronize_pointer_state(PointerButtons::default());
    assert_eq!(
        input.route_pointer(Some(first)),
        PointerRoute::Target(first)
    );
}

#[test]
fn repeated_focused_frames_do_not_suppress_a_new_primary_press() {
    let first = target(1, 1, 1);
    let mut input = InputArbiter::new(first);

    // The workspace calls this before routing pointer events on every
    // focused frame, including the frame that reports a new press.
    input.focus_gained(PointerButtons {
        primary: true,
        ..PointerButtons::default()
    });
    assert_eq!(
        input.route_pointer(Some(first)),
        PointerRoute::Target(first)
    );
    assert!(matches!(
        input.primary_pressed(first, GestureKind::SculptStroke),
        PressResult::Begin(_)
    ));
}

#[test]
fn ui_capture_blocks_viewport_input_without_suppressing_the_control_press() {
    let first = target(1, 1, 1);
    let mut input = InputArbiter::new(first);

    let PressResult::Begin(owner) = input.primary_pressed(first, GestureKind::UiControl) else {
        panic!("an active floating control should capture its press");
    };
    assert!(!owner.kind.allows_viewport_input());
    assert_eq!(
        input.route_pointer(Some(first)),
        PointerRoute::Captured(owner)
    );

    assert_eq!(
        input.primary_released(),
        ReleaseResult::Finished(owner),
        "the control owns the complete press/release sequence"
    );
    assert_eq!(
        input.route_pointer(Some(first)),
        PointerRoute::Target(first)
    );
}

#[test]
fn escape_fences_held_camera_buttons_until_their_own_release() {
    let first = target(1, 1, 1);
    let second = target(2, 2, 2);

    for (kind, buttons) in [
        (
            GestureKind::CameraOrbit,
            PointerButtons {
                secondary: true,
                ..PointerButtons::default()
            },
        ),
        (
            GestureKind::CameraPan,
            PointerButtons {
                middle: true,
                ..PointerButtons::default()
            },
        ),
    ] {
        let mut input = InputArbiter::new(first);
        assert!(matches!(
            input.begin_camera_gesture(first, kind),
            PressResult::Begin(_)
        ));

        assert!(input.escape(buttons).is_some());
        assert_eq!(input.route_pointer(Some(second)), PointerRoute::Suppressed);

        input.synchronize_pointer_state(PointerButtons::default());
        assert_eq!(
            input.route_pointer(Some(second)),
            PointerRoute::Target(second),
            "after the canceled button releases, a later press can target another pane"
        );
    }
}

#[test]
fn focus_loss_cancels_held_secondary_and_middle_gestures() {
    let first = target(1, 1, 1);
    let second = target(2, 2, 2);

    for (kind, buttons) in [
        (
            GestureKind::CameraOrbit,
            PointerButtons {
                secondary: true,
                ..PointerButtons::default()
            },
        ),
        (
            GestureKind::CameraPan,
            PointerButtons {
                middle: true,
                ..PointerButtons::default()
            },
        ),
    ] {
        let mut input = InputArbiter::new(first);
        assert!(matches!(
            input.begin_camera_gesture(first, kind),
            PressResult::Begin(_)
        ));

        assert!(input.focus_lost(buttons).is_some());
        input.focus_gained(buttons);
        assert_eq!(input.route_pointer(Some(second)), PointerRoute::Suppressed);

        input.synchronize_pointer_state(PointerButtons::default());
        assert_eq!(
            input.route_pointer(Some(second)),
            PointerRoute::Target(second)
        );
    }
}

#[test]
fn camera_gesture_capture_ends_only_on_its_own_button_release() {
    let first = target(1, 1, 1);
    let second = target(2, 2, 2);

    for (kind, other_kind) in [
        (GestureKind::CameraOrbit, GestureKind::CameraPan),
        (GestureKind::CameraPan, GestureKind::CameraOrbit),
    ] {
        let mut input = InputArbiter::new(first);
        let PressResult::Begin(owner) = input.begin_camera_gesture(first, kind) else {
            panic!("the safe camera gesture should capture its pane");
        };
        assert_eq!(
            input.request_activation(second),
            ActivationResult::DeferredUntilInputIdle
        );

        assert_eq!(
            input.camera_gesture_released(other_kind),
            ReleaseResult::Unclaimed,
            "a chord's unrelated button release must not finish the held gesture"
        );
        assert_eq!(input.capture(), Some(owner));
        assert_eq!(input.active(), first);

        assert_eq!(
            input.camera_gesture_released(kind),
            ReleaseResult::Finished(owner)
        );
        assert_eq!(input.active(), second);
    }
}

#[test]
fn held_camera_button_started_on_chrome_stays_blocked_after_crossing_panes() {
    let first = target(1, 1, 1);
    let second = target(2, 2, 2);
    let mut input = InputArbiter::new(first);
    input.suppress_non_primary_buttons_until_release(PointerButtons {
        secondary: true,
        ..PointerButtons::default()
    });

    assert_eq!(input.route_pointer(Some(second)), PointerRoute::Suppressed);
    assert_eq!(
        input.begin_camera_gesture(second, GestureKind::CameraOrbit),
        PressResult::Suppressed,
        "a held right button begun on UI cannot start orbit in the pane"
    );

    input.synchronize_pointer_state(PointerButtons::default());
    assert!(matches!(
        input.begin_camera_gesture(second, GestureKind::CameraOrbit),
        PressResult::Begin(owner) if owner.target == second
    ));
}

#[test]
fn wheel_over_other_pane_does_not_queue_focus_switch_during_capture() {
    let first = target(1, 1, 1);
    let second = target(2, 2, 2);
    let mut input = InputArbiter::new(first);
    assert!(matches!(
        input.begin_camera_gesture(first, GestureKind::CameraOrbit),
        PressResult::Begin(_)
    ));

    assert_eq!(
        input.activate_under_pointer(second),
        ActivationResult::IgnoredWhileInputFenced
    );
    assert_eq!(
        input.gesture_finished().map(|owner| owner.target),
        Some(first)
    );
    assert_eq!(input.active(), first);
}

#[test]
fn unrelated_primary_release_does_not_end_safe_gesture_capture() {
    let first = target(1, 1, 1);
    let mut input = InputArbiter::new(first);
    let PressResult::Begin(owner) = input.begin_camera_gesture(first, GestureKind::CameraOrbit)
    else {
        panic!("safe gesture should capture its owner");
    };

    assert_eq!(input.primary_released(), ReleaseResult::Unclaimed);
    assert_eq!(input.capture(), Some(owner));
    assert_eq!(input.gesture_finished(), Some(owner));
}

#[test]
fn press_during_capture_routes_to_the_capture_owner() {
    let first = target(1, 1, 1);
    let mut input = InputArbiter::new(first);
    let PressResult::Begin(owner) = input.primary_pressed(first, GestureKind::Lasso) else {
        panic!("active pane should start the gesture");
    };

    assert_eq!(
        input.primary_pressed(first, GestureKind::Click),
        PressResult::RouteToCapture(owner)
    );
    assert_eq!(input.capture(), Some(owner));
    assert_eq!(input.primary_released(), ReleaseResult::Finished(owner));
}

#[test]
fn divider_press_on_inactive_pane_activates_without_capturing() {
    let first = target(1, 1, 1);
    let second = target(2, 2, 2);
    let mut input = InputArbiter::new(first);

    assert_eq!(
        input.begin_divider_resize(second, 0.5),
        PressResult::ActivateOnly(second)
    );
    assert_eq!(input.active(), second);
    assert_eq!(input.capture(), None);
    assert_eq!(input.primary_released(), ReleaseResult::Suppressed);
}
