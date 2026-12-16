//! Align session tests: cancel and restore paths for session poses and drags.

use std::sync::Arc;

use glam::{Affine3A, Vec3};

use crate::align::state::AlignDrag;
use crate::app::align::test_support::{layer_pose, scene_snapshot};
use crate::app::app_test_support::{named_scene, push_named_layer, test_app};
use crate::edit_mode::EditModeCommand;
use crate::i18n::message_id;

#[test]
fn cancel_marks_restored_layers_unsaved_after_an_open_drag_or_export() {
    for committed in [false, true] {
        let mut app = test_app("align-cancel-unsaved");
        let mut scene = named_scene("fixed", 0.0);
        let fixed = scene.meshes()[0].id();
        let moving = push_named_layer(&mut scene, "moving", 5.0);
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
        let ctx = app.ui.repaint_ctx.clone();
        let mut scene = app.active_context().expect("live test scene");
        scene.arm_align_tool(&ctx);
        scene.tools.align.drag = Some(AlignDrag {
            layer: moving,
            start: Affine3A::IDENTITY,
            grab_local: Vec3::ZERO,
        });
        scene.nudge_align_layer(moving, Affine3A::from_translation(Vec3::X));
        if committed {
            assert!(scene.finish_align_drag());
            // Export clears the saved layer's dirty flag without closing Align.
            scene.document.forget_unsaved_edits(&[moving]);
        }
        assert_eq!(scene.document.has_unsaved_mesh_edits(), !committed);
        scene.cancel_align_session(&ctx);

        let restored = scene.document.scene.as_ref().expect("scene remains live");
        assert!(
            restored
                .meshes()
                .iter()
                .all(|entry| { entry.transform == Affine3A::IDENTITY })
        );
        assert!(
            scene.document.unsaved_edit_layer_ids.contains(&moving),
            "the restored pose needs saving, including when Cancel discards an open drag"
        );
        assert!(!scene.document.unsaved_edit_layer_ids.contains(&fixed));
        assert_eq!(
            scene.document.edit_mode.undo_len(),
            usize::from(committed) + 1
        );
    }
}

#[test]
fn cancel_keeps_the_session_retryable_when_another_edit_is_busy() {
    let mut app = test_app("align-cancel-busy");
    let mut scene = named_scene("fixed", 0.0);
    let moving = push_named_layer(&mut scene, "moving", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let ctx = app.ui.repaint_ctx.clone();
    let mut scene = app.active_context().expect("live scene");
    scene.arm_align_tool(&ctx);
    scene.tools.align.drag = Some(AlignDrag {
        layer: moving,
        start: Affine3A::IDENTITY,
        grab_local: Vec3::ZERO,
    });
    scene.nudge_align_layer(moving, Affine3A::from_translation(Vec3::X));
    let current = scene.document.scene.clone().expect("scene");
    let token = scene
        .document
        .edit_mode
        .begin_scene_edit(&current, moving, EditModeCommand::MoveLayer)
        .expect("another edit owns the scene");
    drop(current);
    let generation = scene.align_worker_mut().generation();

    scene.cancel_align_session(&ctx);

    assert!(
        scene.tools.align.tool.is_armed(),
        "a refused restoration must keep the session available for retry"
    );
    assert!(scene.tools.align.drag.is_some());
    assert!(!scene.tools.align.session_poses.is_empty());
    assert!(scene.align_worker_mut().generation() > generation);
    assert_eq!(
        scene.scene_ui.status_message.as_deref(),
        Some(scene.ui.locale.tr(message_id!("repair-edit-busy")).as_str())
    );
    scene
        .document
        .edit_mode
        .finish_edit_error(token, "Canceled".into());
    scene.cancel_align_session(&ctx);

    assert!(!scene.tools.align.tool.is_armed());
    assert!(scene.tools.align.drag.is_none());
    assert!(
        scene
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()
            .iter()
            .all(|entry| entry.transform == Affine3A::IDENTITY)
    );
    assert_eq!(scene.document.edit_mode.undo_len(), 1);
    assert!(scene.document.unsaved_edit_layer_ids.contains(&moving));
}

#[test]
fn cancel_puts_back_a_scan_added_during_the_session() {
    let mut app = test_app("align-cancel-arrival");
    let mut scene = named_scene("lower", 0.0);
    push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let ctx = egui::Context::default();
    app.active_context()
        .expect("live test scene")
        .arm_align_tool(&ctx);

    let mut next = scene_snapshot(&app);
    let added = push_named_layer(&mut next, "rescan", 9.0);
    app.active_context()
        .expect("live test scene")
        .set_scene(next, false);
    let arrived = layer_pose(&app, added);

    let mut moved = scene_snapshot(&app);
    for entry in moved.meshes_mut() {
        if entry.id() == added {
            entry.transform =
                Affine3A::from_translation(Vec3::new(3.0, -2.0, 1.0)) * entry.transform;
        }
    }
    app.active_context()
        .expect("live test scene")
        .set_scene(moved, false);
    assert_ne!(layer_pose(&app, added), arrived);

    app.active_context()
        .expect("live test scene")
        .cancel_align_session(&ctx);
    assert_eq!(layer_pose(&app, added), arrived);
}

#[test]
fn done_keeps_the_moved_pose_as_one_undo_step() {
    let mut app = test_app("align-done-keeps-pose");
    let mut scene = named_scene("fixed", 0.0);
    let moving = push_named_layer(&mut scene, "moving", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let ctx = app.ui.repaint_ctx.clone();
    let mut scene = app.active_context().expect("live test scene");
    scene.arm_align_tool(&ctx);
    scene.tools.align.drag = Some(AlignDrag {
        layer: moving,
        start: Affine3A::IDENTITY,
        grab_local: Vec3::ZERO,
    });
    scene.nudge_align_layer(moving, Affine3A::from_translation(Vec3::X));
    let moved = Affine3A::from_translation(Vec3::X);
    scene.finish_align_session(&ctx);

    assert!(!scene.tools.align.tool.is_armed());
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        1,
        "Done records the open drag once"
    );
    assert_eq!(
        scene.scene_ui.status_message.as_deref(),
        Some(
            scene
                .ui
                .locale
                .tr(message_id!("align-session-kept"))
                .as_str()
        ),
        "a moved session closes with the kept-poses message"
    );
    drop(scene);
    assert_eq!(
        layer_pose(&app, moving),
        moved,
        "Done leaves the moved scan where it is"
    );
}

#[test]
fn cancel_without_movement_closes_the_session_without_history() {
    let mut app = test_app("align-cancel-still");
    let scene = named_scene("fixed", 0.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let ctx = app.ui.repaint_ctx.clone();
    let mut scene = app.active_context().expect("live test scene");
    scene.arm_align_tool(&ctx);
    scene.cancel_align_session(&ctx);

    assert!(!scene.tools.align.tool.is_armed());
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "an unchanged session records no history"
    );
    assert_eq!(
        scene.scene_ui.status_message.as_deref(),
        Some(
            scene
                .ui
                .locale
                .tr(message_id!("align-session-closed"))
                .as_str()
        ),
        "Cancel on an unchanged session reports a plain close"
    );
}

#[test]
fn done_without_movement_closes_the_session_without_history() {
    let mut app = test_app("align-done-still");
    let scene = named_scene("fixed", 0.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let ctx = app.ui.repaint_ctx.clone();
    let mut scene = app.active_context().expect("live test scene");
    scene.arm_align_tool(&ctx);
    scene.finish_align_session(&ctx);

    assert!(!scene.tools.align.tool.is_armed());
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "an unchanged session records no history"
    );
    assert_eq!(
        scene.scene_ui.status_message.as_deref(),
        Some(
            scene
                .ui
                .locale
                .tr(message_id!("align-session-closed"))
                .as_str()
        ),
        "Done on an unchanged session reports a plain close"
    );
}

#[test]
fn a_layer_without_a_session_pose_counts_as_moved() {
    let mut app = test_app("align-unenrolled-layer");
    let mut scene = named_scene("fixed", 0.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene.clone()));
    let ctx = app.ui.repaint_ctx.clone();
    let mut context = app.active_context().expect("live test scene");
    context.arm_align_tool(&ctx);
    assert!(
        !context.align_session_moved(),
        "an unchanged enrolled layer must not count as moved"
    );

    push_named_layer(&mut scene, "arrival", 5.0);
    context.document.scene = Some(Arc::new(scene));

    assert!(
        context.align_session_moved(),
        "a live layer with no recorded session pose counts as moved"
    );
}

#[test]
fn cancel_without_a_restorable_pose_records_no_history() {
    let mut app = test_app("align-cancel-unenrolled");
    let mut scene = named_scene("fixed", 0.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene.clone()));
    let ctx = app.ui.repaint_ctx.clone();
    let mut context = app.active_context().expect("live test scene");
    context.arm_align_tool(&ctx);
    push_named_layer(&mut scene, "arrival", 5.0);
    context.document.scene = Some(Arc::new(scene));

    context.cancel_align_session(&ctx);

    assert_eq!(
        context.document.edit_mode.undo_len(),
        0,
        "a cancel with no restorable pose must not record an empty history step"
    );
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(
            context
                .ui
                .locale
                .tr(message_id!("align-session-closed"))
                .as_str()
        )
    );
}
