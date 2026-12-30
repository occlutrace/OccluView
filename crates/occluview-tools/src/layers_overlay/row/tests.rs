use occluview_core::{Mesh, SceneMesh};

use super::*;

fn row_params(locale: &LocaleManager, layer_id: SceneMeshId) -> LayerRowParams<'_> {
    LayerRowParams {
        row_width: LAYER_ROW_REMOVE_WIDTH_PX,
        state: LayerRowView {
            visible: true,
            opacity: 1.0,
            tint: [1.0; RGBA_CHANNELS],
            mesh: LayerRowMeshState {
                wireframe: false,
                face_editable: false,
                can_export: false,
            },
            color_display: LayerRowColorDisplay {
                show_vertex_colors: false,
                show_texture: false,
            },
            color_data: LayerRowColorData {
                has_color_data: false,
                has_texture: false,
            },
            contacts: LayerRowContacts {
                marked: false,
                can_read: false,
            },
            unverified_units_extent: None,
        },
        ids: LayerRowIds {
            index: 0,
            layer_id,
            label: "Upper arch",
            hover: None,
            active: false,
            focused: false,
        },
        scene_tabs: None,
        locale,
    }
}

#[test]
fn focused_remove_control_paints_an_accent_focus_ring() {
    let ctx = egui::Context::default();
    let locale = LocaleManager::for_tests();
    let mesh = SceneMesh::new(Mesh::empty());
    let params = row_params(&locale, mesh.id());
    let mut context_request = None;
    let mut scene_action: Option<LayerOverlaySceneAction> = None;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(200.0, 60.0),
            )),
            focused: true,
            events: vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            let tokens = ThemeTokens::from_ui(ui);
            let mut sink = LayerRowSink {
                context_request: &mut context_request,
                scene_action: &mut scene_action,
            };
            show_remove_control(ui, &params, tokens, true, &mut sink);
        },
    );

    output.textures_delta.clear();

    let accent = ThemeTokens::from_context(&ctx).accent();
    assert!(
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == accent
                    && (rect.stroke.width - metrics::FOCUS_STROKE_PX).abs() <= 0.01
                    && rect.stroke_kind == egui::StrokeKind::Inside
            }
            _ => false,
        }),
        "a focused remove control must paint an accent focus ring inside its rect"
    );
}

#[test]
fn focused_eye_control_paints_an_accent_focus_ring() {
    let ctx = egui::Context::default();
    let locale = LocaleManager::for_tests();
    let mesh = SceneMesh::new(Mesh::empty());
    let params = row_params(&locale, mesh.id());
    let mut context_request = None;
    let mut scene_action: Option<LayerOverlaySceneAction> = None;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(200.0, 60.0),
            )),
            focused: true,
            events: vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            let tokens = ThemeTokens::from_ui(ui);
            let mut sink = LayerRowSink {
                context_request: &mut context_request,
                scene_action: &mut scene_action,
            };
            let mut edit = RowEditState {
                visible: true,
                opacity: 1.0,
                tint: [1.0; RGBA_CHANNELS],
                tint_clicked: false,
                changed: false,
            };
            show_eye_control(ui, &params, tokens, &mut edit, &mut sink);
        },
    );
    output.textures_delta.clear();

    let accent = ThemeTokens::from_context(&ctx).accent();
    assert!(
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == accent
                    && (rect.stroke.width - metrics::FOCUS_STROKE_PX).abs() <= 0.01
                    && rect.stroke_kind == egui::StrokeKind::Inside
            }
            _ => false,
        }),
        "a focused eye control must paint an accent focus ring inside its rect"
    );
}

/// Whether the frame in which Tab moves focus to the first widget of `add` paints a focus ring.
fn tab_paints_a_ring(add: impl Fn(&mut egui::Ui, &mut LayerRowSink<'_>)) -> bool {
    let ctx = egui::Context::default();
    let mut context_request = None;
    let mut scene_action: Option<LayerOverlaySceneAction> = None;
    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(320.0, 60.0),
            )),
            focused: true,
            events: vec![tab],
            ..Default::default()
        },
        |ui| {
            let mut sink = LayerRowSink {
                context_request: &mut context_request,
                scene_action: &mut scene_action,
            };
            add(ui, &mut sink);
        },
    );
    output.textures_delta.clear();

    let accent = ThemeTokens::from_context(&ctx).accent();
    output.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Rect(rect) => {
            rect.stroke.color == accent
                && (rect.stroke.width - metrics::FOCUS_STROKE_PX).abs() <= 0.01
        }
        _ => false,
    })
}

#[test]
fn a_focused_layer_row_paints_a_ring() {
    let locale = LocaleManager::for_tests();
    let mesh = SceneMesh::new(Mesh::empty());

    assert!(tab_paints_a_ring(|ui, sink| {
        let mut row = row_params(&locale, mesh.id());
        row.row_width = 300.0;
        show_layer_row(ui, row, sink);
    }));
}

#[test]
fn a_focused_layer_name_paints_a_ring() {
    let locale = LocaleManager::for_tests();
    let mesh = SceneMesh::new(Mesh::empty());
    let params = row_params(&locale, mesh.id());

    assert!(tab_paints_a_ring(|ui, sink| {
        let anchor = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 20.0));
        show_label_control(ui, &params, true, anchor, sink);
    }));
}

#[test]
fn a_focused_tint_swatch_paints_a_ring() {
    let locale = LocaleManager::for_tests();
    let mesh = SceneMesh::new(Mesh::empty());
    let params = row_params(&locale, mesh.id());

    assert!(tab_paints_a_ring(|ui, sink| {
        let mut edit = RowEditState {
            visible: true,
            opacity: 1.0,
            tint: [1.0; RGBA_CHANNELS],
            tint_clicked: false,
            changed: false,
        };
        show_tint_control(ui, &params, &mut edit, sink);
    }));
}

#[test]
fn opacity_slider_accessibility_matches_the_enabled_control() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let locale = LocaleManager::for_tests();
    let mesh = SceneMesh::new(Mesh::empty());
    let mut params = row_params(&locale, mesh.id());
    params.state.visible = false;
    let mut context_request = None;
    let mut scene_action: Option<LayerOverlaySceneAction> = None;
    let mut edit = RowEditState {
        visible: true,
        opacity: 0.5,
        tint: [1.0; RGBA_CHANNELS],
        tint_clicked: false,
        changed: false,
    };
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(320.0, 60.0),
            )),
            focused: true,
            ..Default::default()
        },
        |ui| {
            let mut sink = LayerRowSink {
                context_request: &mut context_request,
                scene_action: &mut scene_action,
            };
            show_opacity_control(ui, &params, &mut edit, &mut sink);
        },
    );
    output.textures_delta.clear();
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("the opacity slider publishes an AccessKit node");
    let slider = update
        .nodes
        .iter()
        .find_map(|(_, node)| (node.role() == egui::accesskit::Role::Slider).then_some(node))
        .expect("opacity slider node");
    assert!(
        !slider.is_disabled(),
        "the slider is enabled by edit.visible and must not report disabled"
    );
}

#[test]
fn shift_f10_on_the_focused_eye_opens_the_menu() {
    let ctx = egui::Context::default();
    let locale = LocaleManager::for_tests();
    let mesh = SceneMesh::new(Mesh::empty());
    let params = row_params(&locale, mesh.id());
    let mut context_request = None;
    let mut scene_action: Option<LayerOverlaySceneAction> = None;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 60.0));
    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            focused: true,
            events: vec![tab],
            ..Default::default()
        },
        |ui| {
            let tokens = ThemeTokens::from_ui(ui);
            let mut sink = LayerRowSink {
                context_request: &mut context_request,
                scene_action: &mut scene_action,
            };
            let mut edit = RowEditState {
                visible: true,
                opacity: 1.0,
                tint: [1.0; RGBA_CHANNELS],
                tint_clicked: false,
                changed: false,
            };
            show_eye_control(ui, &params, tokens, &mut edit, &mut sink);
        },
    );
    output.textures_delta.clear();
    let eye_id = ctx
        .memory(egui::Memory::focused)
        .expect("Tab focuses the eye control");
    let shift_f10 = egui::Event::Key {
        key: egui::Key::F10,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::SHIFT,
    };
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            focused: true,
            events: vec![shift_f10],
            ..Default::default()
        },
        |ui| {
            let tokens = ThemeTokens::from_ui(ui);
            let mut sink = LayerRowSink {
                context_request: &mut context_request,
                scene_action: &mut scene_action,
            };
            let mut edit = RowEditState {
                visible: true,
                opacity: 1.0,
                tint: [1.0; RGBA_CHANNELS],
                tint_clicked: false,
                changed: false,
            };
            show_eye_control(ui, &params, tokens, &mut edit, &mut sink);
        },
    );
    output.textures_delta.clear();
    assert!(
        egui::Popup::is_id_open(&ctx, eye_id.with("popup")),
        "Shift+F10 on the focused eye control must open the layer menu"
    );
}
