use crate::app::workspace::id::SceneKey;
use crate::mesh_editor::overlay;
use crate::sculpt::kernel::{BrushMode, BrushRayStep};
use crate::sculpt::tool::{SculptTip, SculptToolKind};

use super::super::test_support::{
    app_with_a_live_stroke, pump_sculpt_worker_until_idle, sculpt_strength_wheel_frame,
};

#[test]
#[expect(
    clippy::float_cmp,
    reason = "The queued Finish must preserve the exact parameter, and an idle notch selects an exact catalog value."
)]
fn modified_wheel_waits_for_queued_finish_then_works_when_worker_is_idle() {
    let (mut app, _) = app_with_a_live_stroke("sculpt-wheel-finish-boundary");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    let worker = app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("prepared worker");
    worker.set_queue_paused_for_tests(true);
    assert!(worker.try_apply_ray_step(BrushRayStep {
        origin: [0.0, 0.0, 20.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 100.0,
        clip_plane: None,
        radius_mm: 2.0,
        strength: 0.35,
        mode: BrushMode::Add,
        tip: SculptTip::Ball,
        axis: None,
        hold: false,
        preserve_skirt: false,
        at_ms: 0.0,
    }));

    let ctx = app.ui.repaint_ctx.clone();
    assert!(
        app.active_context()
            .expect("live test scene")
            .commit_sculpt_stroke(&ctx),
        "Finish is admitted behind the ray"
    );
    assert!(app.workspace.scenes[0].tools.sculpt.stroke.is_none());
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .worker_has_pending_work()
    );
    assert!(
        sculpt_strength_wheel_frame(&mut app, &ctx, 50.0),
        "modified wheel remains owned while the released stroke drains"
    );
    assert_eq!(
        overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        SculptToolKind::AddRemove.default_strength(),
        "pending Finish must not change captured brush parameters"
    );

    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .set_queue_paused_for_tests(false);
    pump_sculpt_worker_until_idle(&mut app);
    assert!(!app.workspace.scenes[0].tools.sculpt.is_busy());

    assert!(sculpt_strength_wheel_frame(&mut app, &ctx, 50.0));
    assert_eq!(
        overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        0.45,
        "the next idle notch changes the selected catalog strength"
    );
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "The busy precision gesture must leave the exact default catalog strength."
)]
fn busy_wheel_travel_does_not_complete_an_idle_notch() {
    let (mut app, _) = app_with_a_live_stroke("app-27-busy-wheel-travel");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    let worker = app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("prepared worker");
    worker.set_queue_paused_for_tests(true);
    assert!(worker.try_apply_ray_step(BrushRayStep {
        origin: [0.0, 0.0, 20.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 100.0,
        clip_plane: None,
        radius_mm: 2.0,
        strength: 0.35,
        mode: BrushMode::Add,
        tip: SculptTip::Ball,
        axis: None,
        hold: false,
        preserve_skirt: false,
        at_ms: 0.0,
    }));

    let ctx = app.ui.repaint_ctx.clone();
    assert!(
        app.active_context()
            .expect("live test scene")
            .commit_sculpt_stroke(&ctx),
        "Finish is admitted behind the ray"
    );
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .worker_has_pending_work()
    );
    assert!(
        sculpt_strength_wheel_frame(&mut app, &ctx, 20.0),
        "20 modified points consumed while Finish is busy stay owned"
    );
    assert_eq!(
        overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        SculptToolKind::AddRemove.default_strength(),
        "half a notch consumed while Finish is busy must not step the brush"
    );

    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .set_queue_paused_for_tests(false);
    pump_sculpt_worker_until_idle(&mut app);
    assert!(!app.workspace.scenes[0].tools.sculpt.is_busy());

    assert!(sculpt_strength_wheel_frame(&mut app, &ctx, 20.0));
    assert_eq!(
        overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        SculptToolKind::AddRemove.default_strength(),
        "20 idle points are half of the 40-point notch; the 20 busy points must not complete it"
    );
}
