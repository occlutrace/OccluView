use super::*;

#[test]
fn an_active_stroke_keeps_its_finish_boundary_at_queue_capacity() {
    let (mut app, _layer_id) = app_with_a_live_stroke("sculpt-finish-reserved-slot");
    queue_pressure_rays_to_capacity(&mut app);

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

fn queue_pressure_rays_to_capacity(app: &mut OccluViewApp) {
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
        at_ms: 0.0,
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
