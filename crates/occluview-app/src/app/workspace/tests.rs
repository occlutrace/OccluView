//! Workspace tests: pointer state, escape ownership, and divider restoration.

use super::pointer::{restore_divider_ratio, workspace_owns_escape};
use crate::app::workspace::id::{PaneId, SceneKey};
use crate::app::workspace::input::{
    ActivationResult, GestureKind, GestureOwner, InputArbiter, PaneTarget, PointerButtons,
    PressResult, ReleaseResult,
};
use crate::app::workspace::layout::WorkspaceLayout;

fn captured_owner(kind: GestureKind) -> GestureOwner {
    let target = PaneTarget {
        scene: SceneKey::from_raw_for_test(1, 1).expect("test scene key"),
        pane: PaneId::from_raw_for_test(1).expect("test pane key"),
    };
    let mut input = InputArbiter::new(target);
    match input.primary_pressed(target, kind) {
        PressResult::Begin(owner) => owner,
        other => panic!("expected captured press, got {other:?}"),
    }
}

#[test]
fn click_capture_leaves_escape_for_scene_tools() {
    let click = captured_owner(GestureKind::Click);
    assert!(!workspace_owns_escape(false, Some(click)));
    assert!(!workspace_owns_escape(true, Some(click)));
}

#[test]
fn workspace_cancels_owned_gestures_and_uncontested_layer_drag() {
    let ruler = captured_owner(GestureKind::Ruler);
    assert!(workspace_owns_escape(false, Some(ruler)));
    assert!(workspace_owns_escape(true, None));
    assert!(!workspace_owns_escape(false, None));
}

#[test]
fn divider_cancel_restores_ratio_and_defers_focus_cycle_until_release() {
    let first = PaneTarget {
        scene: SceneKey::from_raw_for_test(1, 1).expect("first scene key"),
        pane: PaneId::from_raw_for_test(1).expect("first pane key"),
    };
    let second = PaneTarget {
        scene: SceneKey::from_raw_for_test(2, 2).expect("second scene key"),
        pane: PaneId::from_raw_for_test(2).expect("second pane key"),
    };
    let mut input = InputArbiter::new(first);
    let initial =
        WorkspaceLayout::side_by_side(first.pane, second.pane, 0.35).expect("distinct panes");
    let mut layout = initial;
    let PressResult::Begin(owner) = input.begin_divider_resize(first, 0.35) else {
        panic!("the active divider should capture its pointer");
    };
    layout = layout.with_ratio(0.72);

    assert_eq!(
        input.request_activation(second),
        ActivationResult::DeferredUntilInputIdle
    );
    assert_eq!(input.active(), first);

    assert_eq!(
        input.escape(PointerButtons {
            primary: true,
            ..PointerButtons::default()
        }),
        Some(owner)
    );
    assert!(restore_divider_ratio(&mut layout, owner));
    assert_eq!(layout, initial);
    assert_eq!(
        input.active(),
        first,
        "Escape must not switch scenes mid-hold"
    );

    assert_eq!(input.primary_released(), ReleaseResult::Suppressed);
    assert_eq!(
        input.active(),
        second,
        "the deferred F6 switch applies on release"
    );
}

#[test]
fn deferred_activation_reconciles_the_single_visible_pane_after_release() {
    let first = PaneTarget {
        scene: SceneKey::from_raw_for_test(1, 1).expect("first scene key"),
        pane: PaneId::from_raw_for_test(1).expect("first pane key"),
    };
    let second = PaneTarget {
        scene: SceneKey::from_raw_for_test(2, 2).expect("second scene key"),
        pane: PaneId::from_raw_for_test(2).expect("second pane key"),
    };
    let mut input = InputArbiter::new(first);
    let mut layout = WorkspaceLayout::single(first.pane);
    let PressResult::Begin(owner) = input.primary_pressed(first, GestureKind::CameraPan) else {
        panic!("the active scene should own the camera gesture");
    };

    assert_eq!(
        input.request_activation(second),
        ActivationResult::DeferredUntilInputIdle
    );
    assert_eq!(layout, WorkspaceLayout::single(first.pane));
    assert_eq!(input.primary_released(), ReleaseResult::Finished(owner));
    assert!(layout.retarget_single_pane(input.active().pane));
    assert_eq!(layout, WorkspaceLayout::single(second.pane));
}

#[test]
fn restore_divider_ratio_returns_false_when_owner_is_not_divider_or_ratio_already_matches() {
    let first = PaneTarget {
        scene: SceneKey::from_raw_for_test(1, 1).expect("first scene key"),
        pane: PaneId::from_raw_for_test(1).expect("first pane key"),
    };
    let second = PaneTarget {
        scene: SceneKey::from_raw_for_test(2, 2).expect("second scene key"),
        pane: PaneId::from_raw_for_test(2).expect("second pane key"),
    };
    let mut input = InputArbiter::new(first);
    let mut layout =
        WorkspaceLayout::side_by_side(first.pane, second.pane, 0.35).expect("distinct panes");
    let PressResult::Begin(owner) = input.begin_divider_resize(first, 0.35) else {
        panic!("the active divider should capture its pointer");
    };

    let expected = layout;
    assert!(!restore_divider_ratio(&mut layout, owner));
    assert_eq!(layout, expected);

    let click = captured_owner(GestureKind::Click);
    let mut changed = layout.with_ratio(0.7);
    let expected = changed;
    assert!(!restore_divider_ratio(&mut changed, click));
    assert_eq!(changed, expected);
}

#[test]
fn shift_f6_cycles_focus_to_the_previous_scene() {
    use super::pointer::WorkspaceInputFrame;
    use super::state::SceneSession;
    use crate::app::OccluViewApp;
    use eframe::egui;

    let ctx = egui::Context::default();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    for name in ["Second", "Third"] {
        let key = app.workspace.ids.allocate_scene().expect("scene key");
        let pane = app.workspace.ids.allocate_pane_id().expect("pane key");
        let session = SceneSession::new(key, pane, name.to_owned(), None, &app.workspace.history);
        app.workspace.scenes.push(session);
    }
    let third = app.workspace.scenes.last().expect("third scene").key;

    ctx.run_ui(
        egui::RawInput {
            focused: true,
            events: vec![egui::Event::Key {
                key: egui::Key::F6,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::SHIFT,
            }],
            ..Default::default()
        },
        |ui| {
            let frame = WorkspaceInputFrame {
                central_layer: ui.layer_id(),
                panes: &[],
                workspace_rect: egui::Rect::NOTHING,
                divider_rect: None,
                modal_open: false,
            };
            app.route_pointer_input(ui.ctx(), &frame);
        },
    )
    .drop_without_applying_deltas();

    assert_eq!(app.workspace.input.active().scene, third);
}

#[test]
fn default_split_uses_the_first_two_scenes_or_a_single_pane() {
    use super::state::{SceneSession, WorkspaceState};
    use crate::app::workspace::layout::DEFAULT_RATIO;

    let mut workspace = WorkspaceState::new(None, "first".to_owned());
    let first = workspace.scenes[0].pane;
    assert_eq!(workspace.default_split(), WorkspaceLayout::single(first));

    let key = workspace.ids.allocate_scene().expect("second scene key");
    let pane = workspace.ids.allocate_pane_id().expect("second pane key");
    let session = SceneSession::new(key, pane, "second".to_owned(), None, &workspace.history);
    workspace.scenes.push(session);
    assert_eq!(
        workspace.default_split(),
        WorkspaceLayout::SideBySide {
            left: first,
            right: pane,
            ratio: DEFAULT_RATIO,
        }
    );

    workspace.scenes.clear();
    assert_eq!(
        workspace.default_split(),
        WorkspaceLayout::single(PaneId::INITIAL)
    );
}

#[test]
fn visible_scenes_use_the_workspace_frame_bounds() {
    use super::state::SceneSession;
    use crate::app::OccluViewApp;
    use eframe::egui;

    let ctx = egui::Context::default();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    let first = app.workspace.scenes[0].key;
    let first_pane = app.workspace.scenes[0].pane;
    let second = app
        .workspace
        .ids
        .allocate_scene()
        .expect("second scene key");
    let second_pane = app
        .workspace
        .ids
        .allocate_pane_id()
        .expect("second pane key");
    let session = SceneSession::new(
        second,
        second_pane,
        "Second".to_owned(),
        None,
        &app.workspace.history,
    );
    app.workspace.scenes.push(session);
    app.workspace.layout =
        WorkspaceLayout::side_by_side(first_pane, second_pane, 0.5).expect("distinct panes");

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(650.0, 600.0));
    let mut workspace_width = 0.0;
    let mut visible = Vec::new();
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            safe_area_insets: Some(egui::SafeAreaInsets(egui::Margin::same(4).into())),
            focused: true,
            ..Default::default()
        },
        |ui| {
            workspace_width = ui.max_rect().width();
            app.show_workspace(ui);
            visible = app.visible_scene_keys(ui.ctx());
        },
    )
    .drop_without_applying_deltas();

    // The root Ui covers the 650-point viewport; after the 8-point divider
    // 642 points remain, at least the 2 * 320 minimum pane width.
    assert!((workspace_width - 650.0).abs() < f32::EPSILON);
    assert!(workspace_width - 8.0 >= 2.0 * 320.0);
    assert_eq!(
        visible,
        vec![first, second],
        "both panes are inside the workspace frame and must be visible"
    );
}
