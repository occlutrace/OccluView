//! Sculpt lifecycle tests: session startup, worker transitions, and scene load effects.

#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use glam::{Affine3A, Vec3};
use occluview_core::test_support::coarse_ridge_mesh;
use occluview_core::{Camera, Mesh, Scene, SceneMesh, Vertex};

use crate::app::OccluViewApp;
use crate::app::app_test_support::{delivered_load, test_app};
use crate::app::layer_export::PendingLayerExports;
use crate::mesh_editor::overlay;
use crate::scene_loading::SceneLoadMode;
use crate::sculpt::kernel::{BrushMode, BrushRayStep};
use crate::sculpt::tool::{SculptTip, SculptToolKind};
use crate::sculpt::worker::SculptWorker;

use super::test_support::{
    app_with_a_live_stroke, densifying_stroke, layer_mesh, pump_sculpt_worker_until_idle,
    sculpt_shadow_len, wait_for_worker_idle,
};

#[test]
fn sculpt_press_on_another_layer_is_ignored_after_hiding_the_edit_target() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-hidden-target");
    app.active_context()
        .expect("live test scene")
        .abort_sculpt_stroke();
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    let mut scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    scene.meshes_mut()[0].visible = false;
    scene.add(SceneMesh::new(
        coarse_ridge_mesh().expect("other visible mesh"),
    ));
    app.active_context()
        .expect("live test scene")
        .update_scene_materials(scene);
    assert!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .has_active_session()
    );
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .session_layer_id(),
        Some(layer_id)
    );
    app.workspace.scenes[0].render.camera = Some(Camera::default());
    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::PointerMoved(viewport.center()),
                egui::Event::PointerButton {
                    pos: viewport.center(),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            app.active_context()
                .expect("live test scene")
                .handle_sculpt_drag(ui.ctx(), &response, false);
        },
    )
    .drop_without_applying_deltas();
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .pending_presses
            .is_empty()
    );
    assert!(app.workspace.scenes[0].tools.sculpt.worker.is_none());
    assert!(app.workspace.scenes[0].tools.sculpt.stroke.is_none());
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
}

fn lay_densifying_dab(app: &mut OccluViewApp) {
    {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            worker.try_apply(densifying_stroke(), BrushMode::Smooth),
            "the dab must be queued"
        );
    }
    let ctx = app.ui.repaint_ctx.clone();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(&ctx);
        let Some(worker) = app.workspace.scenes[0].tools.sculpt.worker.as_ref() else {
            return;
        };
        if worker.is_quiescent() {
            app.active_context()
                .expect("live test scene")
                .poll_sculpt_worker(&ctx);
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the densifying dab never settled"
        );
        assert!(
            wait_for_worker_idle(worker, deadline),
            "the densifying dab never settled"
        );
    }
}

#[test]
fn a_replace_does_not_discard_a_layer_the_operator_is_sculpting() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-vs-replace");
    let committed_vertices = layer_mesh(&app, layer_id).vertices().len();
    lay_densifying_dab(&mut app);
    assert!(
        sculpt_shadow_len(&app) > committed_vertices,
        "the live display geometry has densified"
    );

    let pending = delivered_load(
        &app,
        {
            let mut other = Scene::new();
            other.add(SceneMesh::new(
                Mesh::new(
                    Some("scene-b".to_string()),
                    vec![
                        Vertex::at(Vec3::ZERO),
                        Vertex::at(Vec3::X),
                        Vertex::at(Vec3::Y),
                    ],
                    vec![0, 1, 2],
                )
                .expect("mesh"),
            ));
            other
        },
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );
    let incoming = pending
        .receiver
        .recv()
        .expect("the delivered scene")
        .expect("a valid scene");
    app.active_context()
        .expect("live test scene")
        .apply_scene_load_result(pending, Ok(incoming), &egui::Context::default());

    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("a scene")
            .meshes()
            .iter()
            .map(|entry| entry.mesh.name().unwrap_or_default().to_string())
            .collect::<Vec<_>>(),
        vec!["coarse-ridge".to_string()],
        "a Replace must not destroy the scene a live stroke is sculpting"
    );
    assert!(
        app.ui.pending_replace_open.is_some(),
        "the operator is asked about the work in flight instead"
    );
}

#[test]
fn a_save_does_not_call_a_live_stroke_nothing_to_save() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-vs-save");
    lay_densifying_dab(&mut app);
    assert!(sculpt_shadow_len(&app) > layer_mesh(&app, layer_id).vertices().len());
    assert!(
        app.workspace.scenes[0]
            .document
            .unsaved_edit_layer_ids
            .is_empty(),
        "the fixture really is the uncommitted case: nothing is marked unsaved"
    );

    let pending = app
        .active_context()
        .expect("live test scene")
        .pending_layer_exports();

    assert!(
        matches!(pending, PendingLayerExports::StrokeInFlight),
        "a Save must not report nothing to write while a stroke is changing \
         the layer the operator can see, and must not report the plain \
         `Nothing` a caller reads as \"the scene is clean\""
    );
    assert_eq!(
        app.workspace.scenes[0].presentation.status_message,
        Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("edit-session-busy"))
        ),
        "and the guard says why the save could not finish yet"
    );
}

#[test]
fn an_empty_stroke_does_not_leave_the_guards_latched() {
    let (mut app, _layer_id) = app_with_a_live_stroke("sculpt-empty-stroke");
    assert!(
        app.active_context()
            .expect("live test scene")
            .sculpt_has_live_work(),
        "opening a stroke is already work in progress"
    );

    let ctx = app.ui.repaint_ctx.clone();
    assert!(
        app.active_context()
            .expect("live test scene")
            .commit_sculpt_stroke(&ctx)
    );
    pump_sculpt_worker_until_idle(&mut app);

    assert!(
        !app.workspace.scenes[0].document.has_unsaved_mesh_edits(),
        "an empty stroke is not work the operator has to save"
    );
}

#[test]
fn a_stroke_that_ends_without_a_worker_does_not_latch_the_guards() {
    let (mut app, _layer_id) = app_with_a_live_stroke("sculpt-marker-no-worker");
    app.workspace.scenes[0].tools.sculpt.disarm();
    app.workspace.scenes[0].tools.sculpt.worker = None;

    app.active_context()
        .expect("live test scene")
        .settle_sculpt_work_marker();

    assert!(
        !app.workspace.scenes[0].document.has_unsaved_mesh_edits(),
        "a stroke that ended is not work the guards have to ask about"
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .sculpt_has_live_work()
    );
}

#[test]
fn switching_brush_mode_finishes_a_live_stroke_instead_of_aborting_it() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-mode-switch");
    let committed_vertices = layer_mesh(&app, layer_id).vertices().len();
    lay_densifying_dab(&mut app);
    let densified_vertices = sculpt_shadow_len(&app);
    assert!(
        densified_vertices > committed_vertices,
        "the fixture must densify: {committed_vertices} -> {densified_vertices}"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.stroke.is_some(),
        "the drag is still open when the brush is switched"
    );

    let ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .toggle_sculpt_tool(SculptToolKind::Smooth, &ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed,
        Some(SculptToolKind::Smooth),
        "the new brush is armed"
    );
    assert_eq!(
        app.persistence.settings.last_sculpt_tool,
        SculptToolKind::Smooth,
        "the selected brush is remembered for the next Sculpt-tab entry"
    );
    pump_sculpt_worker_until_idle(&mut app);

    assert_eq!(
        layer_mesh(&app, layer_id).vertices().len(),
        densified_vertices,
        "switching brushes must finish the drag, not revert its geometry"
    );
    assert!(
        app.workspace.scenes[0].document.has_unsaved_mesh_edits(),
        "the finished stroke is work the operator still has to save"
    );
    assert_eq!(
        app.workspace.scenes[0].document.edit_mode.undo_len(),
        1,
        "and it lands as one undoable edit"
    );
}

#[test]
fn toggling_off_does_not_drop_a_worker_with_a_queued_finish() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-toggle-off");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    let committed_vertices = layer_mesh(&app, layer_id).vertices().len();
    lay_densifying_dab(&mut app);
    let densified_vertices = sculpt_shadow_len(&app);
    assert!(
        densified_vertices > committed_vertices,
        "the fixture must densify"
    );

    let ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .toggle_sculpt_tool(SculptToolKind::AddRemove, &ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed, None,
        "the brush is off"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.worker.is_some(),
        "the worker still owes the finished stroke's completion, so the \
         off-toggle must keep it instead of dropping the work"
    );

    pump_sculpt_worker_until_idle(&mut app);

    assert_eq!(
        layer_mesh(&app, layer_id).vertices().len(),
        densified_vertices,
        "the stroke in flight when the brush went off must still land"
    );
    assert!(app.workspace.scenes[0].document.has_unsaved_mesh_edits());
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
    assert!(
        !app.active_context()
            .expect("live test scene")
            .sculpt_has_live_work(),
        "and the guards are not left latched on a stroke that is over"
    );
}

#[test]
fn abort_also_reverts_a_released_stroke_waiting_in_the_worker() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-abort-released");
    let committed = layer_mesh(&app, layer_id);
    let committed_vertices = committed.vertices().len();
    let committed_triangles = committed.triangle_count();
    let committed_topology = committed.topology_id();

    lay_densifying_dab(&mut app);
    assert!(
        sculpt_shadow_len(&app) > committed_vertices,
        "the released stroke has a densified live preview"
    );

    let ctx = app.ui.repaint_ctx.clone();
    assert!(
        app.active_context()
            .expect("live test scene")
            .commit_sculpt_stroke(&ctx),
        "the drag is released"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.stroke.is_none(),
        "no drag is held any more, so only the worker remembers it"
    );
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .worker_has_pending_work(),
        "but the worker still owes the released stroke's completion"
    );

    app.active_context()
        .expect("live test scene")
        .abort_sculpt_stroke();

    let after = layer_mesh(&app, layer_id);
    assert_eq!(
        after.vertices().len(),
        committed_vertices,
        "an abort must revert the work waiting in the worker, not just the drag"
    );
    assert_eq!(after.triangle_count(), committed_triangles);
    assert_eq!(after.topology_id(), committed_topology);
    assert!(
        !app.workspace.scenes[0].document.has_unsaved_mesh_edits(),
        "the reverted stroke is not work the operator has to save"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
    assert!(
        app.workspace.scenes[0].tools.sculpt.worker.is_none(),
        "the session is dropped"
    );
}

#[test]
fn an_active_stroke_keeps_its_finish_boundary_at_queue_capacity() {
    let (mut app, _layer_id) = app_with_a_live_stroke("sculpt-finish-reserved-slot");
    {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        worker.set_queue_paused_for_tests(true);
        let step = BrushRayStep {
            origin: [1000.0, 1000.0, 10.0],
            direction: [0.0, 0.0, -1.0],
            near_mm: 0.0,
            far_mm: 20.0,
            clip_plane: None,
            radius_mm: 0.75,
            strength: 0.35,
            mode: BrushMode::Add,
            tip: SculptTip::Ball,
            axis: None,
            hold: false,
            preserve_skirt: false,
        };
        // Each ray stroke queues two commands; 31 strokes fill 62 slots.
        for _ in 0..31 {
            assert!(
                worker.try_apply_ray_step(step.clone()),
                "pressure ray queued"
            );
            assert!(worker.finish_stroke(), "pressure stroke boundary queued");
        }
        assert!(
            worker.try_apply_ray_step(step),
            "the last ray slot is admitted"
        );
    }

    let ctx = app.ui.repaint_ctx.clone();
    assert!(
        app.active_context()
            .expect("live test scene")
            .commit_sculpt_stroke(&ctx),
        "the reserved slot admits Finish after the queue reaches 63 commands"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.stroke.is_none(),
        "the UI closes the released stroke after queuing Finish"
    );
    assert!(!app.workspace.scenes[0].tools.sculpt.finish_retry);

    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .set_queue_paused_for_tests(false);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(&ctx);
        if app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .is_some_and(SculptWorker::is_quiescent)
        {
            app.active_context()
                .expect("live test scene")
                .poll_sculpt_worker(&ctx);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the queued boundaries never drained"
        );
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            wait_for_worker_idle(worker, deadline),
            "the queued boundaries never drained"
        );
    }
    assert!(
        app.ui.app_error.is_none(),
        "draining the reserved Finish must not fault the worker"
    );
}

#[test]
fn worker_loss_invalidates_an_active_sculpt_stroke() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-worker-loss");
    let committed = layer_mesh(&app, layer_id);
    let committed_vertices = committed.vertices().len();
    let committed_topology = committed.topology_id();
    lay_densifying_dab(&mut app);
    assert!(
        sculpt_shadow_len(&app) > committed_vertices,
        "the stroke has a densified live preview"
    );

    app.workspace.scenes[0].tools.sculpt.worker = None;
    let ctx = app.ui.repaint_ctx.clone();
    assert!(
        !app.active_context()
            .expect("live test scene")
            .commit_sculpt_stroke(&ctx),
        "a stroke cannot finish without its worker"
    );

    let after = layer_mesh(&app, layer_id);
    assert_eq!(
        after.vertices().len(),
        committed_vertices,
        "losing the worker must revert the live shadow, not freeze it on screen"
    );
    assert_eq!(after.topology_id(), committed_topology);
    assert!(!app.workspace.scenes[0].document.has_unsaved_mesh_edits());
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
    assert_eq!(
        app.workspace.scenes[0]
            .presentation
            .status_message
            .as_deref(),
        Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-worker-unavailable"))
                .as_str()
        ),
        "the operator is told why the stroke could not finish"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.stroke.is_none(),
        "the dead drag is not left latched"
    );
}

#[test]
fn entering_sculpt_restores_the_remembered_tool_without_auto_arming_at_startup() {
    let (mut app, _) = app_with_a_live_stroke("sculpt-remembered-tool");
    app.workspace.scenes[0].tools.sculpt.stroke = None;
    app.workspace.scenes[0].tools.sculpt.armed = None;
    app.persistence.settings.last_sculpt_tool = SculptToolKind::Smooth;

    let ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .switch_editor_tab(overlay::EditorTab::Sculpt, &ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed,
        Some(SculptToolKind::Smooth)
    );
}

#[test]
fn leaving_sculpt_tab_aborts_the_live_stroke_and_disarms() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-leave-tab");
    app.workspace.scenes[0].tools.editor_tab = overlay::EditorTab::Sculpt;
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    let committed_vertices = layer_mesh(&app, layer_id).vertices().len();
    lay_densifying_dab(&mut app);
    assert!(
        sculpt_shadow_len(&app) > committed_vertices,
        "the fixture must have a densified live preview"
    );

    let ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .switch_editor_tab(overlay::EditorTab::EditMesh, &ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.editor_tab,
        overlay::EditorTab::EditMesh
    );
    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed, None,
        "leaving Sculpt disarms the brush"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.stroke.is_none(),
        "leaving Sculpt drops the live stroke"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.worker.is_none(),
        "the session is invalidated with the stroke"
    );
    assert_eq!(
        layer_mesh(&app, layer_id).vertices().len(),
        committed_vertices,
        "the uncommitted dab is not committed"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
    assert!(
        !app.active_context()
            .expect("live test scene")
            .sculpt_has_live_work()
    );
}

#[test]
fn ensure_sculpt_session_for_layer_rejects_a_hidden_layer_with_a_live_session() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-hidden-session");
    let mut scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    scene.meshes_mut()[0].visible = false;
    let scene = Arc::new(scene);
    assert!(
        !app.active_context()
            .expect("live test scene")
            .ensure_sculpt_session_for_layer(&scene, 0, layer_id)
    );
}

#[test]
fn arming_sculpt_on_a_nonuniform_layer_reports_the_scale() {
    let mut app = test_app("sculpt-arm-nonuniform");
    let mut scene = Scene::new();
    let index = scene.add(
        SceneMesh::new(coarse_ridge_mesh().expect("ridge mesh"))
            .with_transform(Affine3A::from_scale(Vec3::new(1.0, 2.0, 1.0))),
    );
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let entry = &scene.meshes()[index];
    assert!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_face_selection(entry, scene.as_ref())
    );
    drop(scene);
    let ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .toggle_sculpt_tool(SculptToolKind::AddRemove, &ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed,
        Some(SculptToolKind::AddRemove)
    );
    assert!(app.workspace.scenes[0].tools.sculpt.worker.is_none());
    assert_eq!(
        app.workspace.scenes[0].presentation.status_message,
        Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-nonuniform-scale"))
        ),
        "arming must explain the scale refusal, not claim preparation"
    );
}
