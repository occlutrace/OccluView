//! Gesture routing tests: hotkey and pointer ownership across edit, measure, and sculpt modes.

use std::collections::VecDeque;
use std::sync::Arc;

use eframe::egui;

use occluview_core::{Camera, Scene};

use crate::app::app_test_support::{push_named_layer, test_app};
use crate::app::workspace;
use crate::layers_overlay;
use crate::measure::tool::MeasureMode;
use crate::mesh_editor::overlay::{self, EditorTab};
use crate::sculpt::tool::{SculptTip, SculptToolKind, StrokeState};

use super::{app_with_an_edit_session, press_key};

#[test]
fn brush_hotkeys_survive_a_held_shift() {
    for (key, expected) in [
        (egui::Key::Num1, SculptToolKind::AddRemove),
        (egui::Key::Num2, SculptToolKind::Smooth),
    ] {
        let mut app = app_with_an_edit_session("sculpt-hotkey-shift");

        assert!(
            press_key(&mut app, key, egui::Modifiers::SHIFT),
            "{key:?} with shift must be consumed as the brush hotkey"
        );
        assert_eq!(
            app.workspace.scenes[0].tools.sculpt.armed,
            Some(expected),
            "{key:?} with shift must arm the same brush as the bare digit"
        );
    }
}

#[test]
fn sculpt_hotkeys_switch_to_sculpt_from_edit_mesh() {
    let mut app = app_with_an_edit_session("sculpt-hotkey-tab");
    assert_eq!(
        app.workspace.scenes[0].tools.editor_tab,
        EditorTab::EditMesh
    );
    assert!(app.workspace.scenes[0].tools.sculpt.armed.is_none());

    assert!(
        press_key(&mut app, egui::Key::Num1, egui::Modifiers::NONE),
        "the digit must be consumed from the Edit Mesh tab"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed,
        Some(SculptToolKind::AddRemove),
        "the hotkey arms the brush"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.editor_tab,
        EditorTab::Sculpt,
        "and the tab follows the brush, or the armed tool has no panel"
    );
}

#[test]
fn arming_align_stands_the_other_tools_down() {
    let mut app = test_app("align-arms-alone");
    let mut scene = Scene::new();
    push_named_layer(&mut scene, "lower", 0.0);
    push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0]
        .tools
        .measure
        .arm(MeasureMode::Ruler);
    app.workspace.scenes[0].tools.cut_view.enable();
    assert!(
        app.workspace.scenes[0].tools.measure.is_active(),
        "measure is armed to start"
    );
    assert!(
        app.workspace.scenes[0].tools.cut_view.is_active(),
        "cut is armed to start"
    );

    assert!(
        !app.workspace.scenes[0].tools.align.tool.is_armed(),
        "align starts idle"
    );
    let ctx = egui::Context::default();
    app.active_context()
        .expect("live test scene")
        .arm_align_tool(&ctx);

    assert!(
        app.workspace.scenes[0].tools.align.tool.is_armed(),
        "align takes the pointer"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.armed.is_none(),
        "the sculpt brush is stood down"
    );
    assert!(
        !app.workspace.scenes[0].tools.measure.is_active(),
        "the measure tool is stood down"
    );
    assert!(
        !app.workspace.scenes[0].tools.cut_view.is_active(),
        "the cut tool is stood down"
    );
}

#[test]
fn an_active_stroke_stops_sampling_when_pointer_leaves_viewport() {
    let mut app = app_with_an_edit_session("sculpt-pointer-left");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let layer_id = scene.meshes()[0].id();
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));

    let press = egui::RawInput {
        screen_rect: Some(screen),
        events: vec![
            egui::Event::PointerMoved(screen.center()),
            egui::Event::PointerButton {
                pos: screen.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    ctx.run_ui(press, |ui| {
        ui.allocate_response(ui.available_size(), egui::Sense::click_and_drag());
    })
    .drop_without_applying_deltas();

    app.workspace.scenes[0].tools.sculpt.stroke = Some(StrokeState {
        layer_id,
        last_pointer: [0.0, 0.0],
        input_pointer: [0.0, 0.0],
        last_ray: None,
        hold_seconds: 0.0,
        path_break_pending: false,
        release_pending: false,
        retained_samples: VecDeque::new(),
    });
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = true;

    let outside = egui::RawInput {
        screen_rect: Some(screen),
        events: vec![egui::Event::PointerMoved(egui::pos2(900.0, 900.0))],
        ..Default::default()
    };
    let mut owned = None;
    ctx.run_ui(outside, |ui| {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80.0, 80.0));
        let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        assert!(
            !response.contains_pointer(),
            "the fixture must put the pointer outside the viewport"
        );
        assert!(
            ui.ctx()
                .input(|input| input.pointer.button_down(egui::PointerButton::Primary)),
            "the primary button must still be held, or this is a release frame"
        );
        owned = Some(
            app.active_context()
                .expect("live test scene")
                .handle_sculpt_drag(ui.ctx(), &response, false),
        );
    })
    .drop_without_applying_deltas();

    assert_eq!(
        owned,
        Some(true),
        "the held gesture still belongs to the tool while the pointer is out"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.stroke.is_some(),
        "leaving the viewport must pause the drag, not end it"
    );
    let worker_pending = app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .is_some_and(|worker| {
            worker.has_pending_vertex_update() || worker.has_pending_topology_delta()
        });
    assert!(
        !worker_pending,
        "no dab may be committed while the pointer is outside the viewport"
    );
}

#[test]
fn a_press_on_the_layers_overlay_does_not_start_sculpting() {
    let mut app = app_with_an_edit_session("sculpt-layers-overlay-ownership");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].render.camera = Some(Camera::default());
    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let panel_click = layers_overlay::layer_overlay_rect(viewport, 1).center();
    let input = egui::RawInput {
        screen_rect: Some(viewport),
        events: vec![egui::Event::PointerButton {
            pos: panel_click,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };

    ctx.run_ui(input, |ui| {
        let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        let _ = app
            .active_context()
            .expect("live test scene")
            .handle_sculpt_drag(ui.ctx(), &response, false);
    })
    .drop_without_applying_deltas();

    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .pending_presses
            .is_empty()
    );
    assert!(app.workspace.scenes[0].tools.sculpt.stroke.is_none());
}

#[test]
fn a_same_frame_press_move_outside_and_release_retains_the_press_ray() {
    let mut app = app_with_an_edit_session("sculpt-press-release-same-frame");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].render.camera = Some(Camera::default());
    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let press = egui::pos2(350.0, 200.0);
    let outside = egui::pos2(450.0, 450.0);
    let input = egui::RawInput {
        screen_rect: Some(viewport),
        events: vec![
            egui::Event::PointerMoved(press),
            egui::Event::PointerButton {
                pos: press,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerMoved(outside),
            egui::Event::PointerButton {
                pos: outside,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };

    ctx.run_ui(input, |ui| {
        let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        let _ = app
            .active_context()
            .expect("live test scene")
            .handle_sculpt_drag(ui.ctx(), &response, false);
    })
    .drop_without_applying_deltas();

    let pending = app.workspace.scenes[0]
        .tools
        .sculpt
        .pending_presses
        .front()
        .expect("the raw press must survive a same-frame release");
    assert!(pending.released);
    assert_eq!(pending.press_pointer, [press.x, press.y]);
    assert_eq!(pending.latest_pointer, [press.x, press.y]);
    assert!(pending.break_before_latest);
}

#[test]
fn a_pending_drag_marks_overlay_gap_before_its_latest_ray() {
    let mut app = app_with_an_edit_session("sculpt-pending-path-break");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].tools.sculpt.pending_history = Some(false);
    app.workspace.scenes[0].render.camera = Some(Camera::default());
    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let press = egui::pos2(150.0, 150.0);
    let reentry = egui::pos2(165.0, 160.0);

    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::PointerMoved(press),
                egui::Event::PointerButton {
                    pos: press,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            assert!(
                app.active_context()
                    .expect("live test scene")
                    .handle_sculpt_drag(ui.ctx(), &response, false)
            );
        },
    )
    .drop_without_applying_deltas();

    let start_ray = app.workspace.scenes[0]
        .tools
        .sculpt
        .pending_presses
        .front()
        .expect("the press waits behind pending history")
        .start_step
        .clone();

    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerMoved(egui::pos2(600.0, 600.0))],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            assert!(
                ui.ctx()
                    .input(|input| input.pointer.button_down(egui::PointerButton::Primary))
            );
            assert!(
                app.active_context()
                    .expect("live test scene")
                    .handle_sculpt_drag(ui.ctx(), &response, false)
            );
        },
    )
    .drop_without_applying_deltas();

    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerMoved(reentry)],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            assert!(
                app.active_context()
                    .expect("live test scene")
                    .handle_sculpt_drag(ui.ctx(), &response, false)
            );
        },
    )
    .drop_without_applying_deltas();

    let pending = app.workspace.scenes[0]
        .tools
        .sculpt
        .pending_presses
        .front()
        .expect("the pending gesture remains queued");
    assert!(pending.break_before_latest);
    assert!(pending.moved);
    assert_eq!(pending.press_pointer, [press.x, press.y]);
    assert_eq!(pending.latest_pointer, [reentry.x, reentry.y]);
    assert_eq!(pending.start_step, start_ray, "the first ray stays frozen");
}

#[test]
fn modified_wheel_does_not_change_brush_settings_during_a_stroke() {
    let mut app = app_with_an_edit_session("sculpt-held-wheel-settings");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    let layer_id = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .id();
    app.workspace.scenes[0].tools.sculpt.stroke = Some(StrokeState {
        layer_id,
        last_pointer: [180.0, 180.0],
        input_pointer: [180.0, 180.0],
        last_ray: None,
        hold_seconds: 0.0,
        path_break_pending: false,
        release_pending: false,
        retained_samples: VecDeque::new(),
    });
    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let center = egui::pos2(200.0, 200.0);
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: false,
        ..Default::default()
    };
    let input = egui::RawInput {
        screen_rect: Some(viewport),
        events: vec![
            egui::Event::PointerMoved(center),
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 50.0),
                phase: egui::TouchPhase::Move,
                modifiers: ctrl,
            },
        ],
        ..Default::default()
    };
    let mut used = true;

    ctx.run_ui(input, |ui| {
        let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        used = app
            .active_context()
            .expect("live test scene")
            .adjust_sculpt_brush_from_wheel(ui.ctx(), &response);
    })
    .drop_without_applying_deltas();

    assert!(
        !used,
        "the setting wheel is only active while Sculpt is idle"
    );
    assert_eq!(
        overlay::sculpt_strength(
            &ctx,
            workspace::id::SceneKey::INITIAL,
            SculptToolKind::AddRemove
        ),
        SculptToolKind::AddRemove.default_strength()
    );
    assert_eq!(
        overlay::sculpt_radius_mm(&ctx, workspace::id::SceneKey::INITIAL, SculptTip::Ball),
        SculptTip::Ball.default_radius_mm()
    );
}
