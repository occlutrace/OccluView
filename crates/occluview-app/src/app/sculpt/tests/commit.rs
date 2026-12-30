//! Tests for the sculpt commit boundary.

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use glam::Affine3A;
use occluview_core::test_support::coarse_ridge_mesh;
use occluview_core::{Scene, SceneMesh, SceneMeshId};

use crate::align::state::AlignOverlay;
use crate::app::OccluViewApp;
use crate::app::test_support::test_app;
use crate::sculpt::kernel::test_support::BrushStroke;
use crate::sculpt::kernel::{BrushMode, BrushRayStep};
use crate::sculpt::tool::{PendingSculptPress, SculptTip, SculptToolKind};

use super::super::test_support::{densifying_stroke, layer_mesh, worker_for};

fn a_stroke_that_moves_geometry() -> BrushStroke {
    BrushStroke {
        center: [0.0, 0.0, 4.0],
        radius_mm: 3.0,
        strength: 1.0,
        view_dir: [0.0, 0.0, -1.0],
    }
}

fn app_with_a_sculpt_worker(name: &str) -> (OccluViewApp, SceneMeshId) {
    let mut app = test_app(name);
    let mesh = coarse_ridge_mesh().expect("ridge mesh");
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(mesh));
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let entry = &scene.meshes()[index];
    let layer_id = entry.id();
    assert!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_face_selection(entry, scene.as_ref()),
        "an edit session over the layer"
    );
    let base = Arc::clone(&entry.mesh);
    drop(scene);

    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].tools.sculpt.worker = Some(worker_for(&base, layer_id));
    (app, layer_id)
}

fn pump_worker_until_quiescent(app: &mut OccluViewApp) {
    let ctx = app.ui.repaint_ctx.clone();
    let deadline = Instant::now() + Duration::from_mins(1);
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
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(
            remaining > Duration::ZERO,
            "the sculpt worker never settled on its stroke"
        );
        let idle = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .is_some_and(|worker| worker.wait_until_idle(remaining));
        assert!(idle, "the sculpt worker never settled on its stroke");
    }
}

fn queued_ray_press(layer_id: SceneMeshId, topology_id: u64, pointer_x: f32) -> PendingSculptPress {
    let step = BrushRayStep {
        origin: [0.0, 0.0, 20.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 100.0,
        clip_plane: None,
        radius_mm: 3.5,
        strength: 1.0,
        mode: BrushMode::Add,
        tip: SculptTip::Ball,
        axis: None,
        hold: false,
        preserve_skirt: false,
        at_ms: 0.0,
    };
    PendingSculptPress {
        layer_id,
        topology_id,
        world_to_local: Affine3A::IDENTITY,
        local_per_world: 1.0,
        press_pointer: [pointer_x, 200.0],
        latest_pointer: [pointer_x, 200.0],
        start_step: step.clone(),
        latest_step: step,
        moved: false,
        break_before_latest: false,
        break_after_latest: false,
        released: true,
        travel: Vec::new(),
    }
}

fn pump_until_failure_is_shown(app: &mut OccluViewApp) {
    let ctx = app.ui.repaint_ctx.clone();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(&ctx);
        if app.ui.app_error.is_some() {
            return;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(
            remaining > Duration::ZERO,
            "a terminal worker failure never reached the operator"
        );
        let failed = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .is_some_and(|worker| worker.wait_for_error(remaining));
        assert!(
            failed || app.ui.app_error.is_some(),
            "a terminal worker failure never reached the operator"
        );
    }
}

#[test]
fn every_terminal_failure_exit_raises_the_dialog_and_disarms() {
    // The drain itself fails before any output is read.
    let (mut app, _layer_id) = app_with_a_sculpt_worker("sculpt-failure-drain-exit");
    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .poison_publication_for_tests();
    pump_until_failure_is_shown(&mut app);
    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed, None,
        "the brush must be off: the session it was armed over is gone"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.worker.is_none(),
        "and the dead session must be dropped, not left to refuse every dab"
    );
    assert!(
        app.workspace.scenes[0]
            .presentation
            .status_message
            .is_some(),
        "the status line says so too"
    );
    let detail = app.ui.locale.tr(crate::i18n::message_id!(
        "sculpt-failure-worker-state-poisoned"
    ));
    assert!(
        app.ui
            .app_error
            .as_ref()
            .expect("the dialog")
            .summary
            .contains(&detail),
        "the dialog has to carry the typed reason: {:?}",
        app.ui
            .app_error
            .as_ref()
            .map(|dialog| dialog.summary.clone())
    );

    // The worker reports failure after a successful drain.
    let (mut app, _layer_id) = app_with_a_sculpt_worker("sculpt-failure-late-exit");
    let shadow = app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .shadow();
    let poison = std::thread::spawn(move || {
        let _guard = shadow.write().expect("shadow lock");
        // Poison the shadow lock as an unwinding worker panic would.
        panic!("test poison");
    });
    assert!(poison.join().is_err());
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker")
            .try_apply(a_stroke_that_moves_geometry(), BrushMode::Add),
        "the dab that trips the failure is queued"
    );
    pump_until_failure_is_shown(&mut app);
    assert_eq!(app.workspace.scenes[0].tools.sculpt.armed, None);
    assert!(app.workspace.scenes[0].tools.sculpt.worker.is_none());
    let detail = app
        .ui
        .locale
        .tr(crate::i18n::message_id!("sculpt-failure-shadow-poisoned"));
    assert!(
        app.ui
            .app_error
            .as_ref()
            .expect("the dialog")
            .summary
            .contains(&detail),
        "the dialog has to carry the typed reason"
    );
}

#[test]
fn two_queued_clicks_survive_the_first_remesh_as_separate_undo_units() {
    let (mut app, layer_id) = app_with_a_sculpt_worker("sculpt-queued-remesh-clicks");
    let old_topology = layer_mesh(&app, layer_id).topology_id();
    app.workspace.scenes[0]
        .tools
        .sculpt
        .queue_pending_press(queued_ray_press(layer_id, old_topology, 120.0));
    app.workspace.scenes[0]
        .tools
        .sculpt
        .queue_pending_press(queued_ray_press(layer_id, old_topology, 180.0));

    // The first stroke remeshes while both queued presses target the prior topology.
    {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(worker.try_apply(densifying_stroke(), BrushMode::Smooth));
        assert!(worker.finish_stroke());
    }
    pump_worker_until_quiescent(&mut app);
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
    let remeshed_topology = layer_mesh(&app, layer_id).topology_id();
    assert_ne!(remeshed_topology, old_topology);
    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.pending_presses.len(),
        2
    );
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .pending_presses
            .iter()
            .all(|pending| {
                pending.topology_id == remeshed_topology && pending.layer_id == layer_id
            })
    );

    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    for expected_undo_units in [2, 3] {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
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
        pump_worker_until_quiescent(&mut app);
        assert_eq!(
            app.workspace.scenes[0].document.edit_mode.undo_len(),
            expected_undo_units,
            "each queued click has its own completed history boundary"
        );
    }
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .pending_presses
            .is_empty()
    );
    assert!(app.ui.app_error.is_none());
}

#[test]
fn a_sculpt_commit_revokes_the_alignment_measured_against_the_old_mesh() {
    let (mut app, layer_id) = app_with_a_sculpt_worker("sculpt-commit-revokes-align");
    let fixed_id = {
        let mut scene = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .as_ref()
            .clone();
        let index = scene.add(SceneMesh::new(
            coarse_ridge_mesh().expect("fixed ridge mesh"),
        ));
        let id = scene.meshes()[index].id();
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
        id
    };
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[layer_id, fixed_id]);
    app.active_context()
        .expect("live test scene")
        .mark_fitted_for_tests();
    assert!(
        app.workspace.scenes[0].tools.align.fitted.is_some(),
        "fixture: the pair authorizes a landed fit"
    );
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    app.workspace.scenes[0].tools.align.rejected = vec![0, 1];
    let vertex_count = layer_mesh(&app, layer_id).vertices().len();
    assert!(
        app.active_context()
            .expect("live test scene")
            .apply_deviation_colors(vec![[30, 120, 200, 255]; vertex_count]),
        "the map of the old surface is up before the stroke"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Map
    );

    {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(worker.try_apply(a_stroke_that_moves_geometry(), BrushMode::Add));
        assert!(worker.finish_stroke());
    }
    pump_worker_until_quiescent(&mut app);

    assert_sculpt_commit_revoked_alignment(&mut app);
}

fn assert_sculpt_commit_revoked_alignment(app: &mut OccluViewApp) {
    assert!(
        app.workspace.scenes[0].document.has_unsaved_mesh_edits(),
        "the stroke really committed, so the surface really changed"
    );
    assert!(
        app.workspace.scenes[0].tools.align.fitted.is_none(),
        "a fit measured against the replaced surface is not a refined match for it"
    );
    assert!(!app.workspace.scenes[0].tools.align.settings.show_deviation);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing,
        "the colours describe the surface the stroke replaced"
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .align_overlay_is_up()
    );
    assert!(
        app.workspace.scenes[0].tools.align.rejected.is_empty(),
        "the outlier marks index pairs of a fit that no longer describes this scan"
    );
    let reason = app
        .ui
        .locale
        .tr(crate::i18n::message_id!("align-status-scan-changed"));
    assert_eq!(
        app.workspace.scenes[0].tools.align.status.as_deref(),
        Some(
            app.ui
                .locale
                .tr_with(
                    crate::i18n::message_id!("align-status-remeasure"),
                    &[("reason", &reason)]
                )
                .as_str()
        ),
        "and the operator is told to measure again"
    );
}

#[test]
fn a_sculpt_commit_detaches_a_mark_overlay_from_the_replaced_mesh() {
    let (mut app, layer_id) = app_with_a_sculpt_worker("sculpt-commit-mark-overlay");
    let vertex_count = layer_mesh(&app, layer_id).vertices().len();
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(
                layer_id,
                vec![[200, 40, 40, 255]; vertex_count],
                AlignOverlay::Marks,
            ),
        "the mark preview attaches to the layer"
    );
    assert!(
        app.active_context()
            .expect("live test scene")
            .align_overlay_is_up()
    );
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Marks
    );

    {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(worker.try_apply(densifying_stroke(), BrushMode::Smooth));
        assert!(worker.finish_stroke());
    }
    pump_worker_until_quiescent(&mut app);

    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing,
        "the replaced mesh no longer carries the mark preview"
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .align_overlay_is_up()
    );
    let overlay_present = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer_id)
        .is_some_and(|entry| entry.overlay_colors().is_some());
    assert!(!overlay_present, "no replacement vertex carries mark paint");
}
