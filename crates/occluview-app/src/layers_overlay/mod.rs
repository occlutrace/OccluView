mod color;

mod label;

mod layer_menu;

mod layout;

mod menu_row;

mod row;

mod scene_menu;

use std::path::PathBuf;

use eframe::egui;
use occluview_core::{Scene, SceneMeshId};

use crate::i18n::{message_id, LocaleManager};
use crate::layer_actions::LayerContextRequest;
use crate::ui::accessibility;
use crate::ui::theme;

pub(crate) use color::color32_from_tint;
use label::layer_hover_text;
pub(crate) use label::layer_label;
pub(crate) use layer_menu::{show_layer_context_menu, LayerMenuTarget};
pub(crate) use layout::{
    layer_overlay_desired_height, layer_overlay_rect, LAYER_OVERLAY_BOTTOM_RESERVE_PX,
    LAYER_OVERLAY_TOP_OFFSET_PX,
};
use layout::{LAYER_OVERLAY_CHROME_HEIGHT_PX, LAYER_SCENE_FOOTER_BUTTON_HEIGHT_PX};
pub(crate) use row::LayerRowChange;
use row::{show_layer_row, LayerRowIds, LayerRowView};
pub(crate) use scene_menu::{show_scene_context_menu, SceneContextAction};

const LAYER_LIST_COLLAPSING_ID: &str = "workspace-layers-list-collapse";

/// Minimum width shared by the layer and scene context menus.
const CONTEXT_MENU_WIDTH_PX: f32 = 244.0;

fn layer_list_collapsing_state(ctx: &egui::Context) -> egui::collapsing_header::CollapsingState {
    egui::collapsing_header::CollapsingState::load_with_default_open(
        ctx,
        egui::Id::new(LAYER_LIST_COLLAPSING_ID),
        true,
    )
}

/// Layers panel rect, following its saved collapsed state.
pub(crate) fn current_panel_rect(
    ctx: &egui::Context,
    viewport_rect: egui::Rect,
    layer_count: usize,
) -> egui::Rect {
    let expanded = layer_list_collapsing_state(ctx).is_open();
    layout::layer_overlay_rect_for_state(viewport_rect, layer_count, expanded)
}

/// Row edits and scene actions collected from one panel pass, for the owner to apply after drawing.
#[derive(Default)]
pub(crate) struct LayerOverlayChanges {
    pub(crate) context_request: Option<LayerContextRequest>,
    pub(crate) layer_edits: Vec<LayerRowChange>,
    /// Generic layer focus; does not start or retarget a mesh-edit session.
    pub(crate) focused_layer_id: Option<SceneMeshId>,
    pub(crate) scene_action: Option<LayerOverlaySceneAction>,
    pub(crate) drag_started: Option<LayerDragSource>,
    /// Tab rectangles, so the app routes drops without owning mutations.
    pub(crate) scene_tab_rects: Vec<(u64, egui::Rect)>,
    pub(crate) scene_create_rect: Option<egui::Rect>,
}

/// A scene tab supplied by the workspace owner.
#[derive(Clone, Copy)]
pub(crate) struct LayerSceneTab<'a> {
    pub(crate) id: u64,
    pub(crate) name: &'a str,
}

/// Scene tabs and the active scene, supplied by the workspace owner.
#[derive(Clone, Copy)]
pub(crate) struct LayerSceneTabs<'a> {
    pub(crate) scenes: &'a [LayerSceneTab<'a>],
    pub(crate) active_scene_id: u64,
    /// Whether a new scene can be created; the footer shows its button.
    pub(crate) can_create: bool,
}

/// Action from the scene-tab footer or a layer context menu: activate, close, create, or transfer a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayerOverlaySceneAction {
    Activate(u64),
    Close(u64),
    Create,
    TransferToNew {
        layer_id: SceneMeshId,
    },
    Transfer {
        layer_id: SceneMeshId,
        scene_id: u64,
    },
}

/// Source identity for a layer drag; the label and tint come from the row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LayerDragSource {
    pub(crate) scene_id: u64,
    pub(crate) layer_id: SceneMeshId,
    pub(crate) label: String,
    pub(crate) tint: [f32; 4],
}

/// Contact state passed in from the contact feature, not read from the scene.
pub(crate) struct LayerContactRows<'a> {
    /// Whether each layer wears contact marks; a short slice means not marked.
    /// A reading paints both arches, so both rows offer to close it.
    pub(crate) marked: &'a [bool],
    /// Whether a reading can be opened for each layer; a short slice means no.
    pub(crate) readable: &'a [bool],
}

/// Draw the Layers panel, its row list, and the scene footer; returns the
/// collected edits and actions without changing the scene.
#[expect(
    clippy::too_many_arguments,
    reason = "Panel entry takes scene state, layer ids, tabs, contacts, and collected changes."
)]
#[expect(
    clippy::too_many_lines,
    reason = "The panel paints rows, footer, and popup in one frame."
)]
pub(crate) fn show_panel(
    ui: &mut egui::Ui,
    viewport_rect: egui::Rect,
    scene: &Scene,
    paths: &[PathBuf],
    active_layer_id: Option<SceneMeshId>,
    focused_layer_id: Option<SceneMeshId>,
    scene_tabs: Option<&LayerSceneTabs<'_>>,
    contacts: LayerContactRows<'_>,
    locale: &LocaleManager,
) -> LayerOverlayChanges {
    let layer_count = scene.meshes().len();
    let mut layer_edits = Vec::new();
    let mut layer_context_request = None;
    let mut focused_layer_change = None;
    let mut scene_action = None;
    let mut drag_started = None;
    let mut scene_tab_rects = Vec::new();
    let mut scene_create_rect = None;

    let collapsing_state = layer_list_collapsing_state(ui.ctx());
    let expanded = collapsing_state.is_open();
    let overlay_rect = layout::layer_overlay_rect_for_state(viewport_rect, layer_count, expanded);
    ui.scope_builder(egui::UiBuilder::new().max_rect(overlay_rect), |ui| {
        theme::overlay_frame(theme::ThemeTokens::from_ui(ui)).show(ui, |ui| {
            let overlay_inner_width = (overlay_rect.width() - 20.0).max(0.0);
            ui.set_min_width(overlay_inner_width);
            ui.set_max_width(overlay_inner_width);
            let title = locale.tr(message_id!("layers-title"));
            let (toggle_response, _, _) = collapsing_state
                .show_header(ui, |ui| show_header(ui, layer_count, locale))
                .body_unindented(|ui| {
                    show_header_separator(ui, overlay_inner_width);
                    // The footer stays outside this scroll area even when the
                    // list is long; empty scenes still reserve one row.
                    let rows_height =
                        (overlay_rect.height() - LAYER_OVERLAY_CHROME_HEIGHT_PX).max(0.0);
                    egui::ScrollArea::vertical()
                        .max_height(rows_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (index, entry) in scene.meshes().iter().enumerate() {
                                let label = layer_label(paths, entry, index, locale);
                                let hover = layer_hover_text(paths, entry, index, locale);
                                let interaction = show_layer_row(
                                    ui,
                                    overlay_inner_width,
                                    LayerRowView {
                                        visible: entry.visible,
                                        opacity: entry.opacity,
                                        tint: entry.tint,
                                        wireframe: entry.wireframe,
                                        face_editable: !entry.mesh.is_point_cloud()
                                            && entry.mesh.triangle_count() > 0,
                                        can_export: !entry.mesh.vertices().is_empty(),
                                        show_vertex_colors: entry.show_vertex_colors,
                                        show_texture: entry.show_texture
                                            && entry.show_vertex_colors,
                                        has_color_data: entry.mesh.carries_color_data(),
                                        has_texture: entry.mesh.texture().is_some(),
                                        unverified_units_extent: (entry.import_units().confidence
                                            == occluview_core::UnitConfidence::Ambiguous)
                                            .then(|| entry.import_bbox().size().max_element()),
                                        contacts: contacts
                                            .marked
                                            .get(index)
                                            .copied()
                                            .unwrap_or(false),
                                        can_read_contacts: contacts
                                            .readable
                                            .get(index)
                                            .copied()
                                            .unwrap_or(false),
                                    },
                                    LayerRowIds {
                                        index,
                                        layer_id: entry.id(),
                                        label: &label,
                                        hover: Some(hover.as_str()),
                                        active: active_layer_id == Some(entry.id()),
                                        focused: focused_layer_id == Some(entry.id()),
                                    },
                                    &mut layer_context_request,
                                    scene_tabs,
                                    &mut scene_action,
                                    locale,
                                );
                                if let Some(edit) = interaction.edit {
                                    layer_edits.push(edit);
                                }
                                focused_layer_change =
                                    interaction.focused_layer_id.or(focused_layer_change);
                                if interaction.drag_started {
                                    drag_started = scene_tabs.map(|tabs| LayerDragSource {
                                        scene_id: tabs.active_scene_id,
                                        layer_id: entry.id(),
                                        label: label.clone(),
                                        tint: entry.tint,
                                    });
                                }
                            }
                        });
                });
            accessibility::button(&toggle_response, &title, true, Some(expanded));

            if let Some(scene_tabs) = scene_tabs {
                let footer = show_scene_footer(ui, overlay_inner_width, scene_tabs, locale);
                scene_tab_rects = footer.tab_rects;
                scene_create_rect = footer.create_rect;
                if let Some(action) = footer.action {
                    scene_action = Some(action);
                }
            }
        });
    });

    LayerOverlayChanges {
        context_request: layer_context_request,
        layer_edits,
        focused_layer_id: focused_layer_change,
        scene_action,
        drag_started,
        scene_tab_rects,
        scene_create_rect,
    }
}

struct SceneFooterChanges {
    tab_rects: Vec<(u64, egui::Rect)>,
    create_rect: Option<egui::Rect>,
    action: Option<LayerOverlaySceneAction>,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "The scene tab count is a small UI value represented in f32."
)]
fn show_scene_footer(
    ui: &mut egui::Ui,
    inner_width: f32,
    scene_tabs: &LayerSceneTabs<'_>,
    locale: &LocaleManager,
) -> SceneFooterChanges {
    let mut changes = SceneFooterChanges {
        tab_rects: Vec::with_capacity(scene_tabs.scenes.len()),
        create_rect: None,
        action: None,
    };

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);
    let has_create_button = scene_tabs.can_create;
    let plus_width = if has_create_button { 24.0 } else { 0.0 };
    let gaps = if scene_tabs.scenes.is_empty() {
        0.0
    } else {
        4.0 * scene_tabs.scenes.len() as f32
    };
    let tab_width = if scene_tabs.scenes.is_empty() {
        0.0
    } else {
        ((inner_width - plus_width - gaps).max(0.0) / scene_tabs.scenes.len() as f32).max(0.0)
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for tab in scene_tabs.scenes {
            let selected = tab.id == scene_tabs.active_scene_id;
            let button = egui::Button::selectable(
                selected,
                egui::RichText::new(tab.name).size(10.5).color(if selected {
                    theme::ThemeTokens::from_ui(ui).text()
                } else {
                    theme::ThemeTokens::from_ui(ui).text_weak()
                }),
            )
            .truncate();
            let response = ui.add_sized([tab_width, LAYER_SCENE_FOOTER_BUTTON_HEIGHT_PX], button);
            accessibility::button(&response, tab.name, true, Some(selected));
            let response = response.on_hover_text(format!(
                "{}\n{}",
                tab.name,
                locale.tr(message_id!("workspace-middle-close-hint"))
            ));
            if response.clicked_by(egui::PointerButton::Middle) {
                changes.action = Some(LayerOverlaySceneAction::Close(tab.id));
            }
            if response.clicked() {
                changes.action = Some(LayerOverlaySceneAction::Activate(tab.id));
            }
            changes.tab_rects.push((tab.id, response.rect));
        }

        if has_create_button {
            let label = locale.tr(message_id!("workspace-scene-new"));
            let response = ui.add_sized(
                [plus_width, LAYER_SCENE_FOOTER_BUTTON_HEIGHT_PX],
                egui::Button::new(egui::RichText::new("+").size(15.0)),
            );
            accessibility::button(&response, &label, true, None);
            let response = response.on_hover_text(&label);
            if response.clicked() {
                changes.action = Some(LayerOverlaySceneAction::Create);
            }
            changes.create_rect = Some(response.rect);
        }
    });

    // Button rects from this pass let the app resolve drag destinations in the same frame.
    changes
}

fn show_header(ui: &mut egui::Ui, layer_count: usize, locale: &LocaleManager) {
    let count_text = locale.tr_plural(message_id!("layers-count"), &[], &[("count", layer_count)]);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(locale.tr(message_id!("layers-title")))
                .color(theme::ThemeTokens::from_ui(ui).text())
                .size(12.0)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(count_text)
                    .color(theme::ThemeTokens::from_ui(ui).text_weak())
                    .size(11.0),
            );
        });
    });
}

fn show_header_separator(ui: &mut egui::Ui, inner_width: f32) {
    ui.add_space(4.0);
    let y = ui.cursor().min.y;
    let left = ui.cursor().min.x;
    ui.painter().hline(
        egui::Rangef::new(left, left + inner_width),
        y,
        egui::Stroke::new(1.0_f32, theme::ThemeTokens::from_ui(ui).hairline()),
    );
    ui.add_space(4.0);
}
