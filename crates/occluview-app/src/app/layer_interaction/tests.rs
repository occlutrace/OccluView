#![allow(
    clippy::expect_used,
    reason = "Layer interaction tests assert fixture setup and expected scene state."
)]

use eframe::egui;
use occluview_core::Scene;

use super::{MeshSelectionDrag, discard_lasso_outline};
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use crate::layers_overlay::{LayerDragSource, LayerOverlayChanges, LayerRowChange};

/// Horizontal offset of the antagonist layer in the reading fixture.
const ANTAGONIST_X_OFFSET: f32 = 0.1;
/// Horizontal offset of the bystander layer in the reading fixture.
const BYSTANDER_X_OFFSET: f32 = 5.0;
/// Number of layers in the reading fixture.
const READING_LAYER_COUNT: usize = 3;
/// Horizontal coordinate of the lasso fixture point.
const LASSO_POINT_X: f32 = 10.0;
/// Vertical coordinate of the lasso fixture point.
const LASSO_POINT_Y: f32 = 20.0;
/// Number of RGBA channels in a layer tint.
const TINT_CHANNELS: usize = 4;

#[test]
fn a_reading_marks_both_of_its_arches() {
    use crate::app::test_support::{push_named_layer, test_app};
    use crate::contact::state::ContactPair;

    let mut app = test_app("reading-marks-both-arches");
    let mut scene = Scene::new();
    let subject = push_named_layer(&mut scene, "lower", 0.0);
    let antagonist = push_named_layer(&mut scene, "upper", ANTAGONIST_X_OFFSET);
    let _bystander = push_named_layer(&mut scene, "wax", BYSTANDER_X_OFFSET);
    let scene = super::Arc::new(scene);
    app.workspace.scenes[0].document.scene = Some(super::Arc::clone(&scene));
    app.workspace.scenes[0].tools.contacts.open(ContactPair {
        subject,
        antagonist,
    });

    let (marked, readable) = app
        .active_context()
        .expect("live test scene")
        .contact_rows(scene.as_ref());

    assert_eq!(marked.len(), READING_LAYER_COUNT, "one row per layer");
    assert!(
        marked[0] && marked[1],
        "both scans of the reading wear the marks: {marked:?}"
    );
    assert!(
        !marked[2],
        "a layer outside the pair is not a participant: {marked:?}"
    );
    assert_eq!(
        readable,
        vec![true, true, true],
        "every layer here has a visible antagonist to read against"
    );
}

#[test]
fn context_menu_drops_only_an_in_progress_lasso() {
    let mut lasso = Some(MeshSelectionDrag::Lasso {
        points: vec![egui::pos2(LASSO_POINT_X, LASSO_POINT_Y)],
    });
    assert!(discard_lasso_outline(&mut lasso));
    assert!(lasso.is_none());

    let mut marquee = Some(MeshSelectionDrag::Rect {
        origin: egui::pos2(1.0, 1.0),
        current: egui::pos2(2.0, 2.0),
    });
    assert!(!discard_lasso_outline(&mut marquee));
    assert!(matches!(marquee, Some(MeshSelectionDrag::Rect { .. })));
}

#[test]
fn showing_a_layer_from_the_panel_clears_its_hidden_stack_entry() {
    use crate::app::test_support::{named_scene, test_app};

    let mut app = test_app("hidden-stack-show-panel");
    let scene = named_scene("scan", 0.0);
    let layer_id = scene.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(super::Arc::new(scene));
    let ctx = egui::Context::default();
    let edit = |visible| LayerRowChange {
        index: 0,
        visible,
        opacity: 1.0,
        tint: [0.0; TINT_CHANNELS],
        tint_clicked: false,
    };

    for visible in [false, true] {
        let scene = app.workspace.scenes[0]
            .document
            .scene
            .clone()
            .expect("scene");
        let mut context = app.active_context().expect("live test scene");
        context.apply_layer_overlay_changes(
            scene,
            &[],
            LayerOverlayChanges {
                layer_edits: vec![edit(visible)],
                ..LayerOverlayChanges::default()
            },
            &ctx,
        );
    }

    let document = &app.workspace.scenes[0].document;
    assert!(document.scene.as_ref().expect("scene").meshes()[0].visible);
    assert!(
        !document.hidden_layer_stack.contains(&layer_id),
        "a layer shown again must not stay queued as hidden"
    );
}

#[test]
fn restoring_a_hidden_layer_marks_the_scene_as_used() {
    use crate::app::test_support::{named_scene, test_app};

    let mut app = test_app("restore-hidden-preserves-undo");
    let mut scene = named_scene("scan", 0.0);
    let layer_id = scene.meshes()[0].id();
    scene.meshes_mut()[0].visible = false;
    app.workspace.scenes[0].document.scene = Some(super::Arc::new(scene));
    app.workspace.scenes[0].document.hidden_layer_stack = vec![layer_id];

    app.active_context()
        .expect("live test scene")
        .restore_last_hidden_layer(&egui::Context::default());

    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    assert!(scene.meshes()[0].visible);
    assert!(
        app.workspace.scenes[0].preserve_on_transfer_undo,
        "restoring a layer is user activity that transfer undo must keep"
    );
}

#[test]
fn layer_context_bridge_split_keeps_the_only_scene_handle() {
    use crate::app::test_support::{named_scene, test_app};

    let mut app = test_app("bridge-split-align-handle");
    let scene = named_scene("scan", 0.0);
    let layer_id = scene.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(super::Arc::new(scene));
    app.workspace.scenes[0].tools.align.tool.arm();
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("test scene")
        .clone();
    let scene_ptr = super::Arc::as_ptr(&scene);
    let ctx = egui::Context::default();

    app.active_context()
        .expect("live test scene")
        .apply_layer_overlay_changes(
            scene,
            &[],
            LayerOverlayChanges {
                context_request: Some(LayerContextRequest {
                    index: 0,
                    layer_id,
                    action: LayerContextAction::BridgeSplit,
                }),
                layer_edits: Vec::new(),
                ..LayerOverlayChanges::default()
            },
            &ctx,
        );

    let document = &app.workspace.scenes[0].document;
    assert_eq!(
        super::Arc::as_ptr(document.scene.as_ref().expect("scene")),
        scene_ptr,
        "finishing the armed Align session must keep the live scene handle"
    );
    assert!(
        app.workspace.scenes[0].tools.bridge_split_active(),
        "the Bridge Split session starts for the picked layer"
    );
}

#[test]
fn removing_a_layer_drops_its_translucent_restore_entry() {
    use crate::app::test_support::{named_scene, push_named_layer, test_app};

    let mut app = test_app("remove-translucent-restore");
    let mut scene = named_scene("lower", 0.0);
    let removed = push_named_layer(&mut scene, "upper", 1.0);
    app.workspace.scenes[0].document.scene = Some(super::Arc::new(scene));
    app.workspace.scenes[0]
        .document
        .translucent_layer_restore
        .insert(removed, 1.0);
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("test scene")
        .clone();
    let ctx = egui::Context::default();

    app.active_context()
        .expect("live test scene")
        .apply_layer_overlay_changes(
            scene,
            &[],
            LayerOverlayChanges {
                context_request: Some(LayerContextRequest {
                    index: 1,
                    layer_id: removed,
                    action: LayerContextAction::Remove,
                }),
                layer_edits: Vec::new(),
                ..LayerOverlayChanges::default()
            },
            &ctx,
        );

    let document = &app.workspace.scenes[0].document;
    assert_eq!(
        document.scene.as_ref().expect("scene").meshes().len(),
        1,
        "the remaining layer stays"
    );
    assert!(
        !document.translucent_layer_restore.contains_key(&removed),
        "a removed layer must not keep a translucent restore entry"
    );
}

#[test]
fn activation_press_does_not_start_a_layer_drag() {
    use std::sync::Arc;

    use crate::app::test_support::{named_scene, test_app};
    use crate::app::workspace::input::PointerRoute;

    let mut app = test_app("layer-drag-activation");
    let scene_key = app.workspace.scenes[0].key;
    let model = named_scene("scan", 0.0);
    let layer_id = model.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(Arc::new(model));
    let mut changes = LayerOverlayChanges {
        drag_started: Some(LayerDragSource {
            scene_id: scene_key.id.get(),
            layer_id,
            label: "scan".to_owned(),
            tint: [0.0; TINT_CHANNELS],
        }),
        ..LayerOverlayChanges::default()
    };
    let mut context = app.active_context().expect("live test scene");
    // After a focus loss and an activating press, InputArbiter suppresses the
    // route and starts no gesture capture, so this egui drag_started has no owner.
    context.input_route = PointerRoute::Suppressed;
    context.input_capture = None;
    context.input_allowed = false;
    context.apply_layer_overlay_intents(&mut changes);
    assert!(
        context.layer_drag.is_none(),
        "a press that only activates the window must not start a layer drag"
    );
}
