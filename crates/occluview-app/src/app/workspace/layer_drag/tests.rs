use eframe::egui::{self, LayerId, Order, Rect, pos2, vec2};

use occluview_core::{Mesh, SceneMesh};

use super::MAX_DRAG_LABEL_CHARS;
use super::drag_label_text;
use crate::app::test_support::test_app;
use crate::app::workspace::commands::{LayerDragPayload, LayerDropTarget, SplitSide};
use crate::app::workspace::id::SceneKey;
use crate::app::workspace::layout::edge_drop_band;
use crate::app::workspace::pointer::{VisiblePane, WorkspaceInputFrame};

fn layer_payload(source: SceneKey) -> LayerDragPayload {
    LayerDragPayload {
        source,
        layer: SceneMesh::new(Mesh::empty()).id(),
        label: "layer".to_owned(),
        tint: [0.0; 4],
    }
}

fn input_frame(panes: &[VisiblePane], workspace_rect: Rect) -> WorkspaceInputFrame<'_> {
    WorkspaceInputFrame {
        central_layer: LayerId::new(Order::Background, egui::Id::new("layer-drag-test")),
        panes,
        workspace_rect,
        divider_rect: None,
        modal_open: false,
    }
}

#[test]
fn source_scene_canvas_is_not_a_target_and_middle_cancels() {
    let app = test_app("layer-drag-source");
    let scene = &app.workspace.scenes[0];
    let workspace = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
    let panes = [VisiblePane {
        key: scene.key,
        pane: scene.pane,
        name: scene.name.clone(),
        frame: workspace,
        canvas: workspace,
    }];
    let frame = input_frame(&panes, workspace);
    let ctx = egui::Context::default();
    let payload = layer_payload(scene.key);

    assert_eq!(
        app.resolve_layer_drop_target(&ctx, pos2(550.0, 560.0), &frame, &payload),
        None
    );
    assert_eq!(
        app.resolve_layer_drop_target(&ctx, pos2(100.0, 560.0), &frame, &payload),
        Some(LayerDropTarget::SplitEdge {
            side: SplitSide::Left,
            rect: edge_drop_band(workspace, SplitSide::Left),
        })
    );
}

#[test]
fn split_edge_target_persists_only_inside_the_release_margin() {
    let mut app = test_app("layer-drag-margin");
    let scene_key = app.workspace.scenes[0].key;
    let scene_pane = app.workspace.scenes[0].pane;
    let workspace = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
    let split = LayerDropTarget::SplitEdge {
        side: SplitSide::Left,
        rect: edge_drop_band(workspace, SplitSide::Left),
    };
    app.workspace.layer_drop_target = Some(split);
    let panes = [VisiblePane {
        key: scene_key,
        pane: scene_pane,
        name: String::new(),
        frame: workspace,
        canvas: workspace,
    }];
    let frame = input_frame(&panes, workspace);
    let ctx = egui::Context::default();
    let payload = layer_payload(scene_key);

    assert_eq!(
        app.resolve_layer_drop_target(&ctx, pos2(420.0, 560.0), &frame, &payload),
        Some(split)
    );
    assert_eq!(
        app.resolve_layer_drop_target(&ctx, pos2(460.0, 560.0), &frame, &payload),
        None
    );
}

#[test]
fn scene_create_control_is_a_target_and_source_tab_cancels() {
    let mut app = test_app("layer-drag-create-chrome");
    let scene_key = app.workspace.scenes[0].key;
    let scene_pane = app.workspace.scenes[0].pane;
    let workspace = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
    let panes = [VisiblePane {
        key: scene_key,
        pane: scene_pane,
        name: String::new(),
        frame: workspace,
        canvas: workspace,
    }];
    let frame = input_frame(&panes, workspace);
    let ctx = egui::Context::default();
    let payload = layer_payload(scene_key);
    let create = Rect::from_min_size(pos2(700.0, 560.0), vec2(80.0, 20.0));
    app.workspace.scene_create_rect = Some(create);
    assert_eq!(
        app.resolve_layer_drop_target(&ctx, pos2(720.0, 570.0), &frame, &payload),
        Some(LayerDropTarget::NewScene { rect: create })
    );
    let tab = Rect::from_min_size(pos2(700.0, 400.0), vec2(80.0, 20.0));
    app.workspace.scene_tab_rects = vec![(scene_key, tab)];
    assert_eq!(
        app.resolve_layer_drop_target(&ctx, pos2(720.0, 410.0), &frame, &payload),
        None,
        "chrome cancels the drag even inside the source canvas"
    );
}

#[test]
fn drag_label_text_caps_untrusted_layer_names() {
    let long = "x".repeat(10_000);
    let text = drag_label_text(&long);
    assert_eq!(text.chars().count(), MAX_DRAG_LABEL_CHARS);
    assert!(text.ends_with('…'));
    assert_eq!(drag_label_text("short"), "short");
}
