//! Align drag history tests: unsaved marks, round-trip cancellation, and undo.

use std::sync::Arc;

use eframe::egui;
use glam::{Affine3A, Quat, Vec3};

use crate::align::drag::rotation_about_pivot;
use crate::align::state::AlignDrag;
use crate::app::test_support::{named_scene, push_named_layer, scene_names_for_context, test_app};
use crate::edit_mode::EditModeController;
use crate::i18n::message_id;

#[test]
fn a_drag_that_returns_to_its_start_leaves_no_unsaved_mark_or_history_step() {
    let mut app = test_app("drag-round-trip");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    assert!(
        !target.document.has_unsaved_mesh_edits(),
        "fixture starts clean"
    );

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::ZERO,
    });

    let out = Affine3A::from_translation(Vec3::new(3.0, 0.0, 0.0));
    let back = Affine3A::from_translation(Vec3::new(-3.0, 0.0, 0.0));
    target.nudge_align_layer(layer_id, out);
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "an unreleased move is work the operator can see: the load guard reads this"
    );
    target.nudge_align_layer(layer_id, back);

    let acted = target.finish_align_drag();

    assert!(!acted, "a drag that ended where it started is not an edit");
    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        start,
        "the pose is back where it began"
    );
    assert!(
        !target.document.has_unsaved_mesh_edits(),
        "nothing changed, so nothing may be reported as unsaved"
    );
    assert!(
        target.document.edit_mode.undo_layer_id().is_none(),
        "and no undo step may have been recorded"
    );
}

#[test]
fn a_drag_that_returns_to_its_start_keeps_edits_that_were_already_unsaved() {
    let mut app = test_app("drag-round-trip-prior-edits");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.document.mark_mesh_edits_unsaved(layer_id);
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "fixture starts dirty"
    );

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(3.0, 0.0, 0.0)),
    );
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(-3.0, 0.0, 0.0)),
    );

    target.finish_align_drag();

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "a drag that cancelled itself must not erase edits the layer already had"
    );
}

#[test]
fn a_drag_that_returns_to_its_start_keeps_another_layers_unsaved_edits() {
    let mut app = test_app("drag-round-trip-other-layer");
    let mut target = app.active_context().expect("test scene");
    let mut scene = named_scene("scene-a", 0.0);
    let other_id = push_named_layer(&mut scene, "scene-b", 20.0);
    target.document.scene = Some(Arc::new(scene));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.document.mark_mesh_edits_unsaved(other_id);

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(3.0, 0.0, 0.0)),
    );
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(-3.0, 0.0, 0.0)),
    );

    target.finish_align_drag();

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "the other layer's unsaved work must survive the round-trip drag"
    );
    assert_eq!(scene_names_for_context(&target).len(), 2);
}

#[test]
fn a_drag_that_ends_somewhere_else_is_still_one_undoable_unsaved_edit() {
    let mut app = test_app("drag-real-move");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(4.0, 0.0, 0.0)),
    );
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(1.0, 0.0, 0.0)),
    );
    let ended = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    assert_ne!(ended, start, "fixture: the scan ended somewhere else");

    assert!(target.finish_align_drag(), "a real move is a recorded edit");
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "a move the operator kept is unsaved work"
    );
    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        ended,
        "the pose the operator released on is the one that stays"
    );

    target.apply_history_navigation_now(false, &egui::Context::default());

    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        start,
        "one Ctrl+Z returns the whole gesture"
    );
}

#[test]
fn a_round_trip_drag_does_not_clear_work_committed_mid_gesture() {
    let mut app = test_app("drag-round-trip-mid-gesture");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::ZERO,
    });

    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(3.0, 0.0, 0.0)),
    );
    assert!(target.document.has_unsaved_mesh_edits());

    target.document.mark_mesh_edits_unsaved(layer_id);

    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(-3.0, 0.0, 0.0)),
    );
    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        start,
        "fixture: the pose is back where it began"
    );

    target.finish_align_drag();

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "an edit that landed during the gesture must still be unsaved work"
    );
}

#[test]
fn a_second_nudge_does_not_forget_a_mid_gesture_commit() {
    let mut app = test_app("drag-round-trip-refreshed-witness");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::ZERO,
    });

    let out = Affine3A::from_translation(Vec3::new(3.0, 0.0, 0.0));
    target.nudge_align_layer(layer_id, out);
    target.document.mark_mesh_edits_unsaved(layer_id);
    target.nudge_align_layer(layer_id, out);
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(-6.0, 0.0, 0.0)),
    );
    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        start,
        "fixture: the pose is back where it began"
    );

    target.finish_align_drag();

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "an edit that landed mid-gesture must survive however many nudges followed it"
    );
}

#[test]
fn an_unreleased_drag_does_not_enter_the_committed_edit_set() {
    let mut app = test_app("drag-provisional-separation");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(Vec3::new(2.0, 0.0, 0.0)),
    );

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "an unreleased move is work: the guards must still see it"
    );
    assert!(
        !target.document.unsaved_edit_layer_ids.contains(&layer_id),
        "but it is not a committed edit, so it must stay out of the set: a set \
         cannot tell the gesture's own mark from work that landed mid-drag"
    );

    target.finish_align_drag();

    assert!(
        target.document.unsaved_edit_layer_ids.contains(&layer_id),
        "releasing the gesture commits it into the set"
    );
}

#[test]
fn canceling_manual_alignment_restores_pose_and_clears_pointer_state() {
    let mut app = test_app("cancel-manual-align");
    let mut model = named_scene("moving", 0.0);
    let layer = model.meshes()[0].id();
    let before = Affine3A::from_translation(Vec3::X);
    model.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::Y);
    app.workspace.scenes[0].document.scene = Some(Arc::new(model));
    let mut scene = app.active_context().expect("live scene");
    scene.tools.align.drag = Some(AlignDrag {
        layer,
        start: before,
        grab_local: Vec3::ZERO,
    });
    scene.tools.align.drag_last_pointer_pos = Some(egui::pos2(10.0, 20.0));
    scene.tools.align.drag_modifiers = Some(egui::Modifiers::CTRL);
    scene.tools.align.drag_pose_changed = true;
    scene.document.unsaved_drag_pose = true;

    scene.rollback_align_drag();

    assert_eq!(
        scene.document.scene.as_ref().expect("scene").meshes()[0].transform,
        before
    );
    assert!(scene.tools.align.drag.is_none());
    assert!(scene.tools.align.drag_last_pointer_pos.is_none());
    assert!(scene.tools.align.drag_modifiers.is_none());
    assert!(!scene.tools.align.drag_pose_changed);
    assert!(!scene.document.unsaved_drag_pose);
}

#[test]
fn a_turn_in_place_reports_zero_distance_moved() {
    let mut app = test_app("drag-rotation-status");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let (layer_id, start, centre) = {
        let entry = &target.document.scene.as_ref().expect("scene").meshes()[0];
        (entry.id(), entry.transform, entry.mesh.bbox().center())
    };
    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::ZERO,
    });
    // A quarter turn about the scan centre keeps the centre at (0.5, 0.5, 0), while
    // the local origin's translation moves from (0, 0, 0) to (1, 0, 0).
    let turn = rotation_about_pivot(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), centre);
    target.nudge_align_layer(layer_id, turn);
    let moved = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    assert!(
        (moved.transform_point3(centre) - centre).length() < 1e-4,
        "fixture: an in-place turn must keep the scan centre fixed"
    );

    assert!(target.finish_align_drag());

    let actual = target.tools.align.status.clone();
    let expected = target.ui.locale.tr_with(
        message_id!("align-drag-moved"),
        &[("name", "scene-a"), ("moved", "0.00")],
    );
    assert_eq!(
        actual.as_deref(),
        Some(expected.as_str()),
        "a turn in place moves the scan 0.00 mm; the origin shift is not scan motion"
    );
}

#[test]
fn a_drag_that_history_cannot_record_is_reported_unrecorded() {
    let mut app = test_app("drag-history-disabled");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    target.document.edit_mode = EditModeController::new(0, 0);
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::ZERO,
    });
    target.nudge_align_layer(layer_id, Affine3A::from_translation(Vec3::X));

    let acted = target.finish_align_drag();

    assert_eq!(
        target.document.edit_mode.undo_len(),
        0,
        "fixture: disabled history records no undo step"
    );
    let expected = target.ui.locale.tr(message_id!("align-drag-unrecorded"));
    assert!(
        !acted,
        "finish_align_drag must report false when history refused the step"
    );
    assert_eq!(
        target.tools.align.status.as_deref(),
        Some(expected.as_str()),
        "a drag history could not record must not claim Ctrl+Z undoes it"
    );
}
