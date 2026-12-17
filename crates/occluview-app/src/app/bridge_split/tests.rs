#![allow(
    clippy::expect_used,
    reason = "Bridge Split tests assert fixture setup and expected session states."
)]
use super::*;
use crate::align::state::AlignDrag;
use crate::app::test_support::{named_scene, test_app};
use crate::cut::cut_manipulator::DiscPose;
use glam::{Affine3A, Vec3};
use std::sync::Arc;

#[test]
fn bridge_size_control_changes_the_remembered_radius_before_placement() {
    let mut app = test_app("bridge-radius-control");
    let scene = named_scene("jaw", 0.0);
    let entry = &scene.meshes()[0];
    app.workspace.scenes[0].tools.bridge_split.start(entry);
    app.workspace.scenes[0]
        .tools
        .bridge_split_disc
        .arm_with_radius(12.0);
    let ctx = egui::Context::default();
    let mut context = app.active_context().expect("live scene");
    context.apply_bridge_split_panel_action(
        Some(BridgeSplitPanelAction::SetDiscRadiusMm(6.0)),
        &scene,
        entry,
        &ctx,
    );
    assert_eq!(
        context.tools.bridge_split_disc.radius_mm().to_bits(),
        6.0_f32.to_bits()
    );
    assert!(context.tools.bridge_split_disc.pose().is_none());
    assert_eq!(
        context.tools.bridge_split.session().mode(),
        BridgeSplitMode::Following
    );
    assert_eq!(context.document.edit_mode.undo_len(), 0);
}

#[test]
fn bridge_section_close_cancels_the_separator_without_editing_the_scene() {
    let mut app = test_app("bridge-section-close");
    let scene = Arc::new(named_scene("jaw", 0.0));
    let source = scene.meshes()[0].mesh.clone();
    let entry = &scene.meshes()[0];
    app.workspace.scenes[0].document.scene = Some(scene.clone());
    app.workspace.scenes[0].tools.bridge_split.start(entry);
    app.workspace.scenes[0].tools.bridge_split_disc.arm();
    app.workspace.scenes[0].tools.bridge_split_disc.plant_pose(
        DiscPose {
            center: Vec3::ZERO,
            plane_normal: Vec3::Z,
            radius_mm: 4.0,
        },
        true,
    );
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 820.0));
    let panel = crate::cut::cut_ruler::section_panel_rect(viewport).expect("panel fits");
    let close = egui::pos2(panel.right() - 18.0, panel.top() + 16.0);
    let camera = Camera::default();
    let frame_context = BridgeFrameContext {
        camera: &camera,
        scene: &scene,
        entry,
        viewport_rect: viewport,
    };
    let ctx = egui::Context::default();
    for pressed in [None, Some(true), Some(false)] {
        let mut events = vec![egui::Event::PointerMoved(close)];
        if let Some(pressed) = pressed {
            events.push(egui::Event::PointerButton {
                pos: close,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            },
            |ui| {
                let mut context = app.active_context().expect("live scene");
                let (frame, _) = context.build_bridge_split_frame(&ctx, &frame_context);
                context.show_bridge_split_section(BridgeSectionInput {
                    ui,
                    ctx: &ctx,
                    frame_context: &frame_context,
                    frame: &frame,
                    panel_zoom_notches: 0.0,
                });
            },
        )
        .drop_without_applying_deltas();
    }
    assert_eq!(
        app.workspace.scenes[0].tools.bridge_split.session().mode(),
        BridgeSplitMode::Off
    );
    assert!(!app.workspace.scenes[0].tools.bridge_split_disc.is_active());
    assert!(
        !app.workspace.scenes[0]
            .tools
            .bridge_split_section
            .slice_visible()
    );
    assert!(Arc::ptr_eq(
        &app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .mesh,
        &source
    ));
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
}

#[test]
fn align_and_bridge_split_take_exclusive_turns() {
    let mut app = test_app("align-bridge-tool-exclusivity");
    let scene = named_scene("jaw", 0.0);
    let layer_id = scene.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let ctx = app.ui.repaint_ctx.clone();

    app.active_context()
        .expect("live test scene")
        .arm_align_tool(&ctx);
    assert!(app.workspace.scenes[0].tools.align.tool.is_armed());
    let start = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .transform;
    app.workspace.scenes[0].tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: Vec3::new(0.25, 0.25, 0.0),
    });
    app.active_context()
        .expect("live test scene")
        .nudge_align_layer(
            layer_id,
            Affine3A::from_translation(Vec3::new(2.0, -1.0, 0.5)),
        );
    let aligned_pose = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .transform;
    assert_ne!(aligned_pose, start);

    let live_scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    app.active_context()
        .expect("live test scene")
        .begin_bridge_split_from_layer(&live_scene, layer_id);
    assert!(!app.workspace.scenes[0].tools.align.tool.is_armed());
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .transform,
        aligned_pose,
        "switching tools keeps the Align pose"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
    assert_ne!(
        app.workspace.scenes[0].tools.bridge_split.session().mode(),
        BridgeSplitMode::Off
    );

    app.active_context()
        .expect("live test scene")
        .arm_align_tool(&ctx);
    assert!(app.workspace.scenes[0].tools.align.tool.is_armed());
    assert_eq!(
        app.workspace.scenes[0].tools.bridge_split.session().mode(),
        BridgeSplitMode::Off,
        "arming Align discards the other tool's preview and active session"
    );
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .transform,
        aligned_pose,
        "arming Align does not alter the pose Bridge Split left behind"
    );
}
