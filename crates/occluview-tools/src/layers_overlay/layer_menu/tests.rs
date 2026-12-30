use eframe::egui;
use occluview_core::{Mesh, SceneMesh, SceneMeshId};

use crate::i18n::LocaleManager;
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use crate::ui::palette::RGBA_CHANNELS;
use crate::ui::theme::metrics;

use super::super::row::{
    LayerRowColorData, LayerRowColorDisplay, LayerRowContacts, LayerRowIds, LayerRowMeshState,
    LayerRowParams, LayerRowSink, LayerRowView, show_layer_row,
};

const ROW_WIDTH: f32 = 400.0;

#[derive(Default)]
struct RowInput {
    events: Vec<egui::Event>,
    focus: Option<egui::Id>,
}

fn row_view() -> LayerRowView {
    LayerRowView {
        visible: true,
        opacity: 1.0,
        tint: [1.0; RGBA_CHANNELS],
        mesh: LayerRowMeshState {
            wireframe: false,
            face_editable: true,
            can_export: true,
        },
        color_display: LayerRowColorDisplay {
            show_vertex_colors: false,
            show_texture: false,
        },
        color_data: LayerRowColorData {
            has_color_data: true,
            has_texture: true,
        },
        contacts: LayerRowContacts {
            marked: false,
            can_read: true,
        },
        unverified_units_extent: None,
    }
}

fn row_params(locale: &LocaleManager, layer_id: SceneMeshId) -> LayerRowParams<'_> {
    LayerRowParams {
        row_width: ROW_WIDTH,
        state: row_view(),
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

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn run_row_frame(
    ctx: &egui::Context,
    locale: &LocaleManager,
    layer_id: SceneMeshId,
    frame: RowInput,
    request: &mut Option<LayerContextRequest>,
) -> (egui::FullOutput, egui::Rect, egui::Id) {
    let RowInput { events, focus } = frame;
    let mut row_rect = egui::Rect::NOTHING;
    let mut row_id = egui::Id::NULL;
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            focused: true,
            events,
            ..Default::default()
        },
        |ui| {
            let render_ctx = ui.ctx().clone();
            egui::Area::new(egui::Id::new("layer-menu-keyboard-row"))
                .fixed_pos(egui::pos2(40.0, 40.0))
                .show(&render_ctx, |ui| {
                    let size = egui::vec2(
                        ROW_WIDTH,
                        metrics::LAYER_ROW_HEIGHT_PX - metrics::LAYER_ROW_VERTICAL_INSET_PX,
                    );
                    row_rect = egui::Rect::from_min_size(ui.cursor().min, size);
                    row_id = ui.id().with(("layer-row-background", layer_id));
                    if let Some(focus) = focus {
                        ui.ctx().memory_mut(|memory| memory.request_focus(focus));
                    }
                    let params = row_params(locale, layer_id);
                    let mut scene_action = None;
                    let mut sink = LayerRowSink {
                        context_request: &mut *request,
                        scene_action: &mut scene_action,
                    };
                    let _ = show_layer_row(ui, params, &mut sink);
                });
        },
    );
    (output, row_rect, row_id)
}

/// The frame egui asks for after a popup's first, measuring one: its rows take input from here.
fn run_next_frame(ctx: &egui::Context, locale: &LocaleManager, layer_id: SceneMeshId) {
    let mut request = None;
    run_row_frame(ctx, locale, layer_id, RowInput::default(), &mut request)
        .0
        .drop_without_applying_deltas();
    assert_eq!(request, None, "an idle frame activates nothing");
}

fn setup() -> (egui::Context, LocaleManager, SceneMeshId) {
    (
        egui::Context::default(),
        LocaleManager::for_tests(),
        SceneMesh::new(Mesh::empty()).id(),
    )
}

#[test]
fn shift_f10_on_the_row_background_opens_its_menu_at_the_row() {
    let (ctx, locale, layer_id) = setup();
    let mut request = None;
    let (output, row_rect, row_id) =
        run_row_frame(&ctx, &locale, layer_id, RowInput::default(), &mut request);
    output.drop_without_applying_deltas();
    let popup_id = row_id.with("popup");

    let opened = RowInput {
        events: vec![
            egui::Event::PointerMoved(egui::pos2(700.0, 500.0)),
            key_event(egui::Key::F10, egui::Modifiers::SHIFT),
        ],
        focus: Some(row_id),
    };
    let (output, _, _) = run_row_frame(&ctx, &locale, layer_id, opened, &mut request);
    output.drop_without_applying_deltas();
    assert!(
        egui::Popup::is_id_open(&ctx, popup_id),
        "Shift+F10 on the focused row background opens the layer menu"
    );
    run_next_frame(&ctx, &locale, layer_id);
    assert_ne!(
        ctx.memory(egui::Memory::focused),
        Some(row_id),
        "focus moves from the row into the menu"
    );

    let moved = RowInput {
        events: vec![egui::Event::PointerMoved(egui::pos2(650.0, 300.0))],
        focus: None,
    };
    let (output, _, _) = run_row_frame(&ctx, &locale, layer_id, moved, &mut request);
    output.drop_without_applying_deltas();
    let popup_rect = ctx
        .read_response(popup_id)
        .expect("the open menu has an area response")
        .rect;
    let anchor = row_rect.left_bottom();
    assert!(
        (popup_rect.left() - anchor.x).abs() <= 0.5 && (popup_rect.top() - anchor.y).abs() <= 0.5,
        "the menu is anchored to the row edge {anchor:?}, not the pointer: {popup_rect:?}"
    );
    assert!(
        !popup_rect.contains(egui::pos2(650.0, 300.0)),
        "the menu does not move with the pointer"
    );

    let enter = RowInput {
        events: vec![key_event(egui::Key::Enter, egui::Modifiers::NONE)],
        focus: None,
    };
    let (output, _, _) = run_row_frame(&ctx, &locale, layer_id, enter, &mut request);
    output.drop_without_applying_deltas();
    assert_eq!(
        request,
        Some(LayerContextRequest {
            index: 0,
            layer_id,
            action: LayerContextAction::NextTint,
        }),
        "Enter activates the first enabled menu item"
    );
    assert!(
        !egui::Popup::is_id_open(&ctx, popup_id),
        "activating an item closes the menu"
    );
}

#[test]
fn tab_walks_menu_items_and_space_activates() {
    let (ctx, locale, layer_id) = setup();
    let mut request = None;
    let (output, _, row_id) =
        run_row_frame(&ctx, &locale, layer_id, RowInput::default(), &mut request);
    output.drop_without_applying_deltas();
    let opened = RowInput {
        events: vec![key_event(egui::Key::F10, egui::Modifiers::SHIFT)],
        focus: Some(row_id),
    };
    run_row_frame(&ctx, &locale, layer_id, opened, &mut request)
        .0
        .drop_without_applying_deltas();

    run_next_frame(&ctx, &locale, layer_id);

    let tab = RowInput {
        events: vec![key_event(egui::Key::Tab, egui::Modifiers::NONE)],
        focus: None,
    };
    run_row_frame(&ctx, &locale, layer_id, tab, &mut request)
        .0
        .drop_without_applying_deltas();
    let space = RowInput {
        events: vec![key_event(egui::Key::Space, egui::Modifiers::NONE)],
        focus: None,
    };
    let (output, _, _) = run_row_frame(&ctx, &locale, layer_id, space, &mut request);
    output.drop_without_applying_deltas();
    assert_eq!(
        request,
        Some(LayerContextRequest {
            index: 0,
            layer_id,
            action: LayerContextAction::ToggleShowVertexColors,
        }),
        "Tab moves to the second enabled item and Space activates it"
    );
}

#[test]
fn escape_closes_the_keyboard_menu_and_restores_row_background_focus() {
    let (ctx, locale, layer_id) = setup();
    let mut request = None;
    let (output, _, row_id) =
        run_row_frame(&ctx, &locale, layer_id, RowInput::default(), &mut request);
    output.drop_without_applying_deltas();
    let popup_id = row_id.with("popup");
    let opened = RowInput {
        events: vec![key_event(egui::Key::F10, egui::Modifiers::SHIFT)],
        focus: Some(row_id),
    };
    run_row_frame(&ctx, &locale, layer_id, opened, &mut request)
        .0
        .drop_without_applying_deltas();
    assert!(egui::Popup::is_id_open(&ctx, popup_id));

    let escape = RowInput {
        events: vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)],
        focus: None,
    };
    run_row_frame(&ctx, &locale, layer_id, escape, &mut request)
        .0
        .drop_without_applying_deltas();
    assert!(
        !egui::Popup::is_id_open(&ctx, popup_id),
        "Escape closes the keyboard-opened menu"
    );
    assert_eq!(
        ctx.memory(egui::Memory::focused),
        Some(row_id),
        "Escape returns focus to the row background that opened the menu"
    );
    let idle = RowInput::default();
    run_row_frame(&ctx, &locale, layer_id, idle, &mut request)
        .0
        .drop_without_applying_deltas();
    assert_eq!(
        ctx.memory(egui::Memory::focused),
        Some(row_id),
        "the restored focus survives the next frame"
    );
}

#[test]
fn shift_f10_on_the_layer_name_opens_the_menu_and_escape_restores_its_focus() {
    let (ctx, locale, layer_id) = setup();
    let mut request = None;
    let (output, row_rect, row_id) =
        run_row_frame(&ctx, &locale, layer_id, RowInput::default(), &mut request);
    output.drop_without_applying_deltas();
    let tab = || RowInput {
        events: vec![key_event(egui::Key::Tab, egui::Modifiers::NONE)],
        focus: None,
    };
    for _ in 0..3 {
        run_row_frame(&ctx, &locale, layer_id, tab(), &mut request)
            .0
            .drop_without_applying_deltas();
    }
    let label_id = ctx
        .memory(egui::Memory::focused)
        .expect("Tab reaches the layer name");
    assert_ne!(
        label_id, row_id,
        "the third Tab leaves the row background for the eye and then the name label"
    );
    let popup_id = label_id.with("popup");

    let opened = RowInput {
        events: vec![key_event(egui::Key::F10, egui::Modifiers::SHIFT)],
        focus: None,
    };
    run_row_frame(&ctx, &locale, layer_id, opened, &mut request)
        .0
        .drop_without_applying_deltas();
    assert!(
        egui::Popup::is_id_open(&ctx, popup_id),
        "Shift+F10 on the focused layer name opens the layer menu"
    );
    let moved = RowInput {
        events: vec![egui::Event::PointerMoved(egui::pos2(650.0, 300.0))],
        focus: None,
    };
    run_row_frame(&ctx, &locale, layer_id, moved, &mut request)
        .0
        .drop_without_applying_deltas();
    let popup_rect = ctx
        .read_response(popup_id)
        .expect("the open menu has an area response")
        .rect;
    let anchor = row_rect.left_bottom();
    assert!(
        (popup_rect.left() - anchor.x).abs() <= 0.5 && (popup_rect.top() - anchor.y).abs() <= 0.5,
        "the name-opened menu is anchored to the row edge {anchor:?}: {popup_rect:?}"
    );

    let escape = RowInput {
        events: vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)],
        focus: None,
    };
    run_row_frame(&ctx, &locale, layer_id, escape, &mut request)
        .0
        .drop_without_applying_deltas();
    assert!(
        !egui::Popup::is_id_open(&ctx, popup_id),
        "Escape closes the name-opened menu"
    );
    assert_eq!(
        ctx.memory(egui::Memory::focused),
        Some(label_id),
        "Escape returns focus to the layer name that opened the menu"
    );
}

#[test]
fn layer_menu_keeps_its_pinned_width() {
    let (ctx, locale, layer_id) = setup();
    let mut request = None;
    let (output, _, row_id) =
        run_row_frame(&ctx, &locale, layer_id, RowInput::default(), &mut request);
    output.drop_without_applying_deltas();
    let opened = RowInput {
        events: vec![key_event(egui::Key::F10, egui::Modifiers::SHIFT)],
        focus: Some(row_id),
    };
    run_row_frame(&ctx, &locale, layer_id, opened, &mut request)
        .0
        .drop_without_applying_deltas();
    run_next_frame(&ctx, &locale, layer_id);
    let (output, _, _) = run_row_frame(&ctx, &locale, layer_id, RowInput::default(), &mut request);
    output.drop_without_applying_deltas();
    let popup_rect = ctx
        .read_response(row_id.with("popup"))
        .expect("the open menu has an area response")
        .rect;
    // egui gives a popup with no stored size 600 points; the menu fits its rows.
    assert!(
        popup_rect.width() <= 320.0,
        "the menu must fit its rows, got {} ({popup_rect:?})",
        popup_rect.width()
    );
}

#[test]
fn hidden_layer_disables_mesh_editing() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let locale = LocaleManager::for_tests();
    let mut entry = SceneMesh::new(
        occluview_core::test_support::simple_triangle_mesh(Some("Hidden"))
            .expect("valid triangle mesh"),
    );
    entry.visible = false;
    let contacts = super::super::LayerContactRows {
        marked: &[],
        readable: &[],
    };
    let view = super::super::layer_row_view(&entry, &contacts, 0);
    let target = super::LayerMenuTarget {
        label: "Hidden".to_owned(),
        index: 0,
        layer_id: entry.id(),
        visible: view.visible,
        mesh: super::LayerMenuMesh {
            wireframe: view.mesh.wireframe,
            face_editable: view.mesh.face_editable,
            can_export: view.mesh.can_export,
        },
        color_display: super::LayerMenuColorDisplay {
            vertex_colors: view.color_display.show_vertex_colors,
            texture: view.color_display.show_texture,
        },
        color_data: super::LayerMenuColorData {
            colors: view.color_data.has_color_data,
            texture: view.color_data.has_texture,
        },
        contacts: super::LayerMenuContacts {
            marked: view.contacts.marked,
            readable: view.contacts.can_read,
        },
        unverified_units_extent: view.unverified_units_extent,
    };
    let first = hidden_layer_menu_frame(&ctx, &target, &locale);
    first.drop_without_applying_deltas();
    let mut output = hidden_layer_menu_frame(&ctx, &target, &locale);
    output.textures_delta.clear();
    let disabled = output
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|update| {
            update.nodes.iter().find_map(|(_, node)| {
                (node.label() == Some("Mesh Editing")).then(|| node.is_disabled())
            })
        });
    assert_eq!(
        disabled,
        Some(true),
        "a hidden layer cannot enter mesh editing, so the menu row must be disabled"
    );
}

fn hidden_layer_menu_frame(
    ctx: &egui::Context,
    target: &super::LayerMenuTarget,
    locale: &LocaleManager,
) -> egui::FullOutput {
    let mut request = None;
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        },
        |ui| {
            let render_ctx = ui.ctx().clone();
            egui::Area::new(egui::Id::new("tools-125-hidden-layer-menu"))
                .fixed_pos(egui::Pos2::new(20.0, 20.0))
                .show(&render_ctx, |ui| {
                    super::show_layer_context_menu(ui, target, &mut request, locale);
                });
        },
    )
}
