//! Sculpt completion order tests: shadow growth, worker idle waits, and stroke completion.

use std::time::{Duration, Instant};

use crate::app::OccluViewApp;
use crate::sculpt::kernel::BrushMode;

use super::super::test_support::{
    app_with_a_live_stroke, densifying_stroke, layer_mesh, pump_sculpt_worker_until_idle,
    sculpt_shadow_len, wait_for_worker_idle,
};

fn wait_for_shadow_growth(app: &OccluViewApp, above: usize) -> usize {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let len = sculpt_shadow_len(app);
        if len > above {
            return len;
        }
        assert!(
            Instant::now() < deadline,
            "the densifying dab never published (shadow stayed at {above})"
        );
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            wait_for_worker_idle(worker, deadline),
            "the densifying dab never published (shadow stayed at {above})"
        );
    }
}

/// Wait until a topology delta and a sparse vertex update share one frame.
fn wait_for_topology_delta_and_sparse_update(app: &OccluViewApp) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        if worker.has_pending_topology_delta() && worker.has_pending_vertex_update() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the fixture never queued a topology delta and a sparse update together"
        );
        assert!(
            worker.wait_until_idle(deadline.saturating_duration_since(Instant::now())),
            "the fixture never queued a topology delta and a sparse update together"
        );
    }
}

fn queue_densifying_dab_and_wait(app: &mut OccluViewApp) {
    {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            worker.try_apply(densifying_stroke(), BrushMode::Smooth),
            "the densifying dab must be queued"
        );
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    while !app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .has_pending_topology_delta()
    {
        assert!(
            Instant::now() < deadline,
            "the dab never published its delta"
        );
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            wait_for_worker_idle(worker, deadline),
            "the dab never published its delta"
        );
    }
}

fn drain_sculpt_deltas(app: &mut OccluViewApp, ctx: &egui::Context) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .has_pending_topology_delta()
        || app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker")
            .has_pending_vertex_update()
    {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(ctx);
        assert!(
            Instant::now() < deadline,
            "sculpt deltas were never drained"
        );
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            wait_for_worker_idle(worker, deadline),
            "sculpt deltas were never drained"
        );
    }
}

#[test]
fn topology_deltas_flush_before_sparse_writes_and_commit_at_finish() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-delta-before-sparse");
    let initial_topology = layer_mesh(&app, layer_id).topology_id();
    let initial_vertices = layer_mesh(&app, layer_id).vertices().len();

    queue_densifying_dab_and_wait(&mut app);
    // Vertex IDs stay stable across appended topology.
    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .queue_sparse_for_tests(vec![0, 1, 2]);
    wait_for_topology_delta_and_sparse_update(&app);

    let ctx = app.ui.repaint_ctx.clone();
    drain_sculpt_deltas(&mut app, &ctx);

    let worker = app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker");
    let live_vertices = worker.live_geometry().expect("live geometry").0.len();
    assert!(live_vertices > initial_vertices);
    assert_eq!(
        layer_mesh(&app, layer_id).topology_id(),
        initial_topology,
        "the document commits only when the stroke finishes"
    );
    assert!(
        app.active_context()
            .expect("live test scene")
            .commit_sculpt_stroke(&ctx)
    );
    pump_sculpt_worker_until_idle(&mut app);
    let worker = app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker");
    let scene_topology = layer_mesh(&app, layer_id).topology_id();
    assert_ne!(
        scene_topology, initial_topology,
        "the finished stroke must commit its changed topology"
    );
    assert_eq!(
        scene_topology, worker.topology_id,
        "the document and worker share the committed topology identity"
    );
    assert!(
        !worker.has_pending_vertex_update(),
        "the frame must also have drained the sparse update"
    );
    assert!(
        !worker.has_uncommitted_geometry(),
        "the latest completed stroke no longer needs a live preview"
    );
}

#[test]
fn a_finished_stroke_commits_before_a_later_live_topology_delta() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-topology-chain");
    let base_len = sculpt_shadow_len(&app);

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
    let after_first = wait_for_shadow_growth(&app, base_len);

    {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(worker.try_apply(densifying_stroke(), BrushMode::Smooth));
    }
    let after_second = wait_for_shadow_growth(&app, after_first);

    let ctx = app.ui.repaint_ctx.clone();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(&ctx);
        if app.workspace.scenes[0].document.edit_mode.undo_len() == 1
            && layer_mesh(&app, layer_id).vertices().len() == after_first
        {
            break;
        }
        assert!(Instant::now() < deadline, "stroke 1 was never committed");
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            wait_for_worker_idle(worker, deadline),
            "stroke 1 was never committed"
        );
    }

    assert!(app.ui.app_error.is_none(), "no terminal failure");
    assert!(
        app.workspace.scenes[0].tools.sculpt.worker.is_some(),
        "committing stroke 1 must not invalidate the session it belongs to"
    );
    assert!(
        app.workspace.scenes[0].document.has_unsaved_mesh_edits(),
        "stroke 1 is work the operator has to save"
    );
    assert_eq!(
        layer_mesh(&app, layer_id).topology_id(),
        app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker")
            .topology_id,
        "the committed mesh and worker agree while the second stroke stays open"
    );
    assert_eq!(sculpt_shadow_len(&app), after_second);
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker")
            .has_uncommitted_geometry(),
        "rebuilding the viewport must restore the second stroke's live geometry"
    );
}

#[test]
fn multiple_completions_commit_before_the_latest_live_delta() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-completion-chain");
    let mut shadow_len = sculpt_shadow_len(&app);

    for _ in 0..2 {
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
        shadow_len = wait_for_shadow_growth(&app, shadow_len);
    }
    let committed_vertices = shadow_len;
    {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(worker.try_apply(densifying_stroke(), BrushMode::Smooth));
    }
    let final_len = wait_for_shadow_growth(&app, shadow_len);

    let ctx = app.ui.repaint_ctx.clone();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(&ctx);
        if app.workspace.scenes[0].document.edit_mode.undo_len() == 2
            && layer_mesh(&app, layer_id).vertices().len() == committed_vertices
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "both completions never committed"
        );
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            wait_for_worker_idle(worker, deadline),
            "both completions never committed"
        );
    }

    assert!(app.ui.app_error.is_none(), "no terminal failure");
    assert!(
        app.workspace.scenes[0].tools.sculpt.worker.is_some(),
        "the session must survive both commits"
    );
    assert!(app.workspace.scenes[0].document.has_unsaved_mesh_edits());
    assert_eq!(sculpt_shadow_len(&app), final_len);
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker")
            .has_uncommitted_geometry(),
        "older completions must not clear the third stroke's live preview"
    );
}
