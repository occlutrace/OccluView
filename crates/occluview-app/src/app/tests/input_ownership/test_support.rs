//! Scenario helpers for input ownership tests: overlay frames, active modifier
//! moves, and saturated modifier capture across a path break.

use std::collections::VecDeque;
use std::time::Duration;

use eframe::egui;

use occluview_core::Mesh;

use crate::app::OccluViewApp;
use crate::sculpt::kernel::{BrushMode, BrushRayStep};
use crate::sculpt::tool::{SculptTip, SculptToolKind, StrokeState};
use occluview_tools::test_support::SculptWorkerInput;

use super::{
    app_with_an_edit_session, drain_sculpt_worker_until, sculpt_camera, show_occluding_panel,
    spawn_sculpt_worker,
};

pub(super) fn size_overlay_panels(ctx: &egui::Context, viewport: egui::Rect) {
    // Panels need a sizing frame before they hit-test.
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        },
        |ui| {
            ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            show_occluding_panel(ctx);
        },
    )
    .drop_without_applying_deltas();
}

pub(super) fn run_overlay_frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    viewport: egui::Rect,
    events: Vec<egui::Event>,
    hidden: egui::Pos2,
) {
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events,
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            show_occluding_panel(ctx);
            assert!(
                !app.active_context()
                    .expect("live test scene")
                    .viewport_press_owned(ctx, &response, hidden)
            );
            let _ = app
                .active_context()
                .expect("live test scene")
                .handle_sculpt_drag(ctx, &response, false);
        },
    )
    .drop_without_applying_deltas();
}

pub(super) fn assert_overlay_reentry_keeps_the_hidden_centre_clear(committed: &Mesh) {
    assert!(
        committed
            .vertices()
            .iter()
            .any(|vertex| vertex.position[2] > 1.0e-4)
    );
    let middle: Vec<_> = committed
        .vertices()
        .iter()
        .filter(|vertex| vertex.position[0].abs() < 0.1 && vertex.position[1].abs() < 0.1)
        .collect();
    assert!(!middle.is_empty(), "the hidden centre remains in the mesh");
    assert!(
        middle
            .iter()
            .all(|vertex| vertex.position[2].abs() < 1.0e-6),
        "re-entry starts a new path instead of carving across the panel"
    );
}

pub(super) fn assert_history_navigation_restores(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    base: &Mesh,
    committed: &Mesh,
) {
    app.active_context()
        .expect("live test scene")
        .apply_history_navigation_now(false, ctx);
    let undone = &app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("undo scene")
        .meshes()[0]
        .mesh;
    assert_eq!(undone.vertices(), base.vertices());
    assert_eq!(undone.indices(), base.indices());
    app.active_context()
        .expect("live test scene")
        .apply_history_navigation_now(true, ctx);
    let redone = &app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("redo scene")
        .meshes()[0]
        .mesh;
    assert_eq!(redone.vertices(), committed.vertices());
    assert_eq!(redone.indices(), committed.indices());
}

pub(super) fn active_smooth_stroke_fixture() -> (OccluViewApp, egui::Context, egui::Rect, egui::Pos2)
{
    let mut app = app_with_an_edit_session("sculpt-active-modifier-order");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::Smooth);
    app.workspace.scenes[0].render.camera = Some(sculpt_camera(2.0));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let entry = &scene.meshes()[0];
    let layer_id = entry.id();
    app.workspace.scenes[0].tools.sculpt.worker = Some(spawn_sculpt_worker(entry));
    drop(scene);

    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let start = egui::pos2(200.0, 200.0);
    let moved = egui::pos2(210.0, 190.0);
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        },
    )
    .drop_without_applying_deltas();
    app.workspace.scenes[0].tools.sculpt.stroke = Some(StrokeState {
        layer_id,
        last_pointer: [start.x, start.y],
        input_pointer: [start.x, start.y],
        last_ray: None,
        hold_seconds: 0.0,
        path_break_pending: false,
        release_pending: false,
        retained_samples: VecDeque::new(),
    });
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = true;
    (app, ctx, viewport, moved)
}

pub(super) fn run_shifted_move_frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    viewport: egui::Rect,
    moved: egui::Pos2,
    shift: egui::Modifiers,
) -> Option<f32> {
    let mut sampled_strength = None;
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::ModifiersChanged(shift),
                egui::Event::PointerMoved(moved),
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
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
            sampled_strength = app.workspace.scenes[0]
                .tools
                .sculpt
                .stroke
                .as_ref()
                .and_then(|stroke| stroke.last_ray.as_ref())
                .map(|step| step.strength);
        },
    )
    .drop_without_applying_deltas();
    sampled_strength
}

pub(super) fn release_primary_button(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    viewport: egui::Rect,
    pos: egui::Pos2,
) {
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            let _ = app
                .active_context()
                .expect("live test scene")
                .handle_sculpt_drag(ui.ctx(), &response, false);
        },
    )
    .drop_without_applying_deltas();
}

fn saturated_brush_step(mode: BrushMode, x: f32) -> BrushRayStep {
    BrushRayStep {
        origin: [x, 0.25, 10.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 20.0,
        clip_plane: None,
        radius_mm: 0.75,
        strength: 0.35,
        mode,
        tip: SculptTip::Ball,
        axis: None,
        hold: false,
        preserve_skirt: false,
        at_ms: 0.0,
    }
}

pub(super) struct SaturatedModifierFixture {
    pub(super) app: OccluViewApp,
    ctx: egui::Context,
    viewport: egui::Rect,
    remove_point: egui::Pos2,
    outside: egui::Pos2,
    add_point: egui::Pos2,
    final_point: egui::Pos2,
    worker_trace: Vec<SculptWorkerInput>,
}

pub(super) fn saturated_modifier_fixture() -> SaturatedModifierFixture {
    let mut app = app_with_an_edit_session("sculpt-retained-modifier-boundary");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].render.camera = Some(sculpt_camera(2.0));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let entry = &scene.meshes()[0];
    let layer_id = entry.id();
    let worker = spawn_sculpt_worker(entry);
    worker.set_queue_paused_for_tests(true);
    worker.limit_stroke_backlog_for_tests(4);
    let queued = [
        saturated_brush_step(BrushMode::Add, 0.2),
        saturated_brush_step(BrushMode::Smooth, 0.3),
        saturated_brush_step(BrushMode::Relax, 0.4),
        saturated_brush_step(BrushMode::Remove, 0.5),
    ];
    for step in &queued {
        assert!(worker.try_apply_ray_step(step.clone()));
    }
    app.workspace.scenes[0].tools.sculpt.worker = Some(worker);
    app.workspace.scenes[0].tools.sculpt.stroke = Some(StrokeState {
        layer_id,
        last_pointer: [200.0, 200.0],
        input_pointer: [200.0, 200.0],
        last_ray: Some(queued[0].clone()),
        hold_seconds: 0.0,
        path_break_pending: false,
        release_pending: false,
        retained_samples: VecDeque::new(),
    });
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = true;
    drop(scene);

    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let start = egui::pos2(200.0, 200.0);
    let remove_point = egui::pos2(208.0, 192.0);
    let outside = egui::pos2(450.0, 220.0);
    let add_point = egui::pos2(220.0, 180.0);
    let final_point = egui::pos2(228.0, 174.0);
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        },
    )
    .drop_without_applying_deltas();
    SaturatedModifierFixture {
        app,
        ctx,
        viewport,
        remove_point,
        outside,
        add_point,
        final_point,
        worker_trace: Vec::new(),
    }
}

impl SaturatedModifierFixture {
    pub(super) fn drive_modifier_burst(&mut self) {
        let ctx = &self.ctx;
        let viewport = self.viewport;
        let remove_point = self.remove_point;
        let outside = self.outside;
        let add_point = self.add_point;
        let final_point = self.final_point;
        let shift = egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        let control = egui::Modifiers {
            ctrl: true,
            ..Default::default()
        };
        let app = &mut self.app;
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events: vec![
                    egui::Event::ModifiersChanged(shift),
                    egui::Event::PointerMoved(remove_point),
                    egui::Event::PointerMoved(outside),
                    egui::Event::ModifiersChanged(control),
                    egui::Event::PointerMoved(add_point),
                    egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                    egui::Event::PointerMoved(final_point),
                    egui::Event::PointerButton {
                        pos: final_point,
                        button: egui::PointerButton::Primary,
                        pressed: false,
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
    }

    pub(super) fn assert_retained_modifier_samples(&self) {
        let stroke = self.app.workspace.scenes[0]
            .tools
            .sculpt
            .stroke
            .as_ref()
            .expect("release waits for drain");
        assert!(self.app.workspace.scenes[0].tools.sculpt.finish_retry);
        assert_eq!(stroke.retained_samples.len(), 3);
        assert_eq!(stroke.retained_samples[0].step.mode, BrushMode::Remove);
        assert!(!stroke.retained_samples[0].break_before);
        assert_eq!(stroke.retained_samples[1].step.mode, BrushMode::Add);
        assert!(stroke.retained_samples[1].step.preserve_skirt);
        assert!(stroke.retained_samples[1].break_before);
        assert_eq!(stroke.retained_samples[2].step.mode, BrushMode::Add);
        assert!(!stroke.retained_samples[2].step.preserve_skirt);
        assert!(!stroke.retained_samples[2].break_before);
        assert_eq!(
            stroke.retained_samples[0].pointer,
            [self.remove_point.x, self.remove_point.y]
        );
        assert_eq!(
            stroke.retained_samples[1].pointer,
            [self.add_point.x, self.add_point.y]
        );
        assert_eq!(
            stroke.retained_samples[2].pointer,
            [self.final_point.x, self.final_point.y]
        );
    }

    pub(super) fn resume_and_drain(&mut self) {
        let worker = self.app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        worker.set_queue_paused_for_tests(false);
        assert!(
            worker.wait_until_idle(Duration::from_secs(2)),
            "the initial queued rays did not drain"
        );
        worker.set_queue_paused_for_tests(true);
        self.app
            .active_context()
            .expect("live test scene")
            .poll_sculpt_worker(&self.ctx);
        let worker = self.app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        self.worker_trace = worker.queued_input_trace_for_tests();
        worker.set_queue_paused_for_tests(false);
        let app = &mut self.app;
        let ctx = &self.ctx;
        drain_sculpt_worker_until(app, ctx, "retained samples did not finish", |app| {
            app.workspace.scenes[0].tools.sculpt.stroke.is_none()
        });
    }

    pub(super) fn assert_worker_modifier_trace(&self) {
        let trace = &self.worker_trace;
        let suffix: Vec<_> = trace.iter().rev().take(5).copied().collect();
        let suffix = suffix.into_iter().rev().collect::<Vec<_>>();
        assert!(
            matches!(
                suffix.as_slice(),
                [
                    SculptWorkerInput::Ray {
                        mode: BrushMode::Remove,
                        preserve_skirt: false,
                        ..
                    },
                    SculptWorkerInput::BreakPath,
                    SculptWorkerInput::Ray {
                        mode: BrushMode::Add,
                        preserve_skirt: true,
                        ..
                    },
                    SculptWorkerInput::Ray {
                        mode: BrushMode::Add,
                        preserve_skirt: false,
                        ..
                    },
                    SculptWorkerInput::Finish,
                ]
            ),
            "captured modifiers and the path boundary reach the worker in order: {suffix:?}"
        );
    }
}
