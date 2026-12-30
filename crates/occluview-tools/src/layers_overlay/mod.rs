//! Layers overlay: scene tabs, layer rows, tint presets and context menus.

mod color;

mod label;

mod layer_menu;

mod layout;

mod menu_row;

mod row;

mod scene_menu;

use std::path::PathBuf;

use eframe::egui;
use occluview_core::{Scene, SceneMesh, SceneMeshId};

use crate::i18n::{LocaleManager, message_id};
use crate::layer_actions::LayerContextRequest;
use crate::ui::accessibility;
use crate::ui::theme::{self, ThemeTokens, metrics};

pub use crate::ui::theme::metrics::{LAYER_OVERLAY_BOTTOM_RESERVE_PX, LAYER_OVERLAY_TOP_OFFSET_PX};
pub use color::color32_from_tint;
use label::layer_hover_text;
pub use label::layer_label;
pub use layer_menu::{
    LayerMenuColorData, LayerMenuColorDisplay, LayerMenuContacts, LayerMenuMesh, LayerMenuTarget,
    show_layer_context_menu,
};
use layout::{LAYER_OVERLAY_CHROME_HEIGHT_PX, LAYER_SCENE_FOOTER_BUTTON_HEIGHT_PX};
pub use layout::{layer_overlay_desired_height, layer_overlay_rect};
pub use row::LayerRowChange;
use row::{
    LayerRowColorData, LayerRowColorDisplay, LayerRowContacts, LayerRowIds, LayerRowMeshState,
    LayerRowParams, LayerRowSink, LayerRowView, show_layer_row,
};
pub use scene_menu::{SceneContextAction, show_scene_context_menu};

const LAYER_LIST_COLLAPSING_ID: &str = "workspace-layers-list-collapse";

fn layer_list_collapsing_state(ctx: &egui::Context) -> egui::collapsing_header::CollapsingState {
    egui::collapsing_header::CollapsingState::load_with_default_open(
        ctx,
        egui::Id::new(LAYER_LIST_COLLAPSING_ID),
        true,
    )
}

/// Layers panel rect, following its saved collapsed state.
pub fn current_panel_rect(
    ctx: &egui::Context,
    viewport_rect: egui::Rect,
    layer_count: usize,
) -> egui::Rect {
    let expanded = layer_list_collapsing_state(ctx).is_open();
    layout::layer_overlay_rect_for_state(viewport_rect, layer_count, expanded)
}

/// Row edits and scene actions collected from one panel pass, for the owner to apply after drawing.
#[derive(Default)]
pub struct LayerOverlayChanges {
    /// Layer context-menu action collected this pass, if any.
    pub context_request: Option<LayerContextRequest>,
    /// Visibility, opacity, and tint edits produced by layer rows.
    pub layer_edits: Vec<LayerRowChange>,
    /// Generic layer focus; does not start or retarget a mesh-edit session.
    pub focused_layer_id: Option<SceneMeshId>,
    /// Scene tab or layer transfer action collected this pass.
    pub scene_action: Option<LayerOverlaySceneAction>,
    /// Drag source when a layer drag started this pass.
    pub drag_started: Option<LayerDragSource>,
    /// Tab rectangles, so the app routes drops without owning mutations.
    pub scene_tab_rects: Vec<(u64, egui::Rect)>,
    /// Rectangle of the new-scene button, when shown.
    pub scene_create_rect: Option<egui::Rect>,
}

/// A scene tab supplied by the workspace owner.
#[derive(Clone, Copy)]
pub struct LayerSceneTab<'a> {
    /// Stable identity of the scene shown in the tab.
    pub id: u64,
    /// Display name of the tab.
    pub name: &'a str,
}

/// Scene tabs and the active scene, supplied by the workspace owner.
#[derive(Clone, Copy)]
pub struct LayerSceneTabs<'a> {
    /// Tabs in display order.
    pub scenes: &'a [LayerSceneTab<'a>],
    /// Identifier of the currently active scene.
    pub active_scene_id: u64,
    /// Whether a new scene can be created; the footer shows its button.
    pub can_create: bool,
}

/// Action from the scene-tab footer or a layer context menu: activate, close, create, or
/// transfer a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerOverlaySceneAction {
    /// Switch to the scene with this id.
    Activate(u64),
    /// Close the scene with this id.
    Close(u64),
    /// Create a new scene.
    Create,
    /// Move a layer into a newly created scene.
    TransferToNew {
        /// Layer to move into the new scene.
        layer_id: SceneMeshId,
    },
    /// Move a layer into another existing scene.
    Transfer {
        /// Layer being moved between scenes.
        layer_id: SceneMeshId,
        /// Destination scene identifier.
        scene_id: u64,
    },
}

/// Source identity for a layer drag; the label and tint come from the row.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerDragSource {
    /// Scene containing the dragged layer.
    pub scene_id: u64,
    /// Layer being dragged.
    pub layer_id: SceneMeshId,
    /// Row label shown for the dragged layer.
    pub label: String,
    /// Tint color of the dragged layer as RGBA channels.
    pub tint: [f32; crate::ui::palette::RGBA_CHANNELS],
}

/// Contact state passed in from the contact feature, not read from the scene.
pub struct LayerContactRows<'a> {
    /// Whether each layer wears contact marks; a short slice means not marked.
    /// A reading paints both arches, so both rows offer to close it.
    pub marked: &'a [bool],
    /// Whether a reading can be opened for each layer; a short slice means no.
    pub readable: &'a [bool],
}

/// Inputs for drawing the Layers panel.
pub struct LayerPanelRequest<'a> {
    /// Area in which the panel is laid out.
    pub viewport_rect: egui::Rect,
    /// Scene whose layers are listed.
    pub scene: &'a Scene,
    /// Source paths used to label layers.
    pub paths: &'a [PathBuf],
    /// Layer open in the mesh editor, if any.
    pub active_layer_id: Option<SceneMeshId>,
    /// Layer with generic Layers focus, if any.
    pub focused_layer_id: Option<SceneMeshId>,
    /// Scene tabs and footer buttons; `None` hides the footer.
    pub scene_tabs: Option<&'a LayerSceneTabs<'a>>,
    /// Contact state for each layer row.
    pub contacts: LayerContactRows<'a>,
    /// Locale used for labels and hints.
    pub locale: &'a LocaleManager,
}

/// Draw the Layers panel, its row list, and the scene footer; returns the
/// collected edits and actions without changing the scene.
pub fn show_panel(ui: &mut egui::Ui, request: LayerPanelRequest<'_>) -> LayerOverlayChanges {
    let mut changes = LayerOverlayChanges::default();
    let viewport_rect = request.viewport_rect;
    show_panel_frame(ui, viewport_rect, &request, &mut changes);
    changes
}

fn show_panel_frame(
    ui: &mut egui::Ui,
    viewport_rect: egui::Rect,
    input: &LayerPanelRequest<'_>,
    changes: &mut LayerOverlayChanges,
) {
    let mut collapsing_state = layer_list_collapsing_state(ui.ctx());
    let expanded = collapsing_state.is_open();
    let overlay_rect =
        layout::layer_overlay_rect_for_state(viewport_rect, input.scene.meshes().len(), expanded);
    ui.scope_builder(egui::UiBuilder::new().max_rect(overlay_rect), |ui| {
        let tokens = ThemeTokens::from_ui(ui);
        let frame = theme::overlay_frame(tokens);
        // The frame's margins include its border, which also takes width.
        let overlay_inner_width = (overlay_rect.width() - frame.total_margin().sum().x).max(0.0);
        frame.show(ui, |ui| {
            ui.set_min_width(overlay_inner_width);
            ui.set_max_width(overlay_inner_width);
            let title = input.locale.tr(message_id!("layers-title"));
            let toggle_response = show_header_row(ui, &mut collapsing_state, input);
            collapsing_state.show_body_unindented(ui, |ui| {
                show_header_separator(ui, overlay_inner_width);
                show_layer_list(
                    ui,
                    overlay_rect.height(),
                    overlay_inner_width,
                    input,
                    changes,
                );
            });
            accessibility::button(&toggle_response, &title, true, Some(expanded));
            show_scene_footer_section(
                ui,
                overlay_inner_width,
                input.scene_tabs,
                input.locale,
                changes,
            );
        });
    });
}

/// The toggle triangle and the panel title, on one line.
fn show_header_row(
    ui: &mut egui::Ui,
    state: &mut egui::collapsing_header::CollapsingState,
    input: &LayerPanelRequest<'_>,
) -> egui::Response {
    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        // The toggle takes the full indent width, as egui's own header does.
        ui.spacing_mut().item_spacing.x = 0.0;
        let toggle = state.show_toggle_button(ui, theme::paint_disclosure_icon);
        ui.spacing_mut().item_spacing.x = spacing;
        show_header(ui, input.scene.meshes().len(), input.locale);
        toggle
    })
    .inner
}

fn show_layer_list(
    ui: &mut egui::Ui,
    overlay_height: f32,
    overlay_inner_width: f32,
    input: &LayerPanelRequest<'_>,
    changes: &mut LayerOverlayChanges,
) {
    // The footer stays outside this scroll area even when the list is long;
    // empty scenes still reserve one row.
    let rows_height = (overlay_height - LAYER_OVERLAY_CHROME_HEIGHT_PX).max(0.0);
    egui::ScrollArea::vertical()
        .max_height(rows_height)
        // egui's 64 pt floor would push the footer out of a one-row panel.
        .min_scrolled_height(0.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = metrics::SPACE_2XS;
            for (index, entry) in input.scene.meshes().iter().enumerate() {
                let label = layer_label(input.paths, entry, index, input.locale);
                let hover = layer_hover_text(input.paths, entry, index, input.locale);
                let params = LayerRowParams {
                    row_width: overlay_inner_width,
                    state: layer_row_view(entry, &input.contacts, index),
                    ids: LayerRowIds {
                        index,
                        layer_id: entry.id(),
                        label: &label,
                        hover: Some(hover.as_str()),
                        active: input.active_layer_id == Some(entry.id()),
                        focused: input.focused_layer_id == Some(entry.id()),
                    },
                    scene_tabs: input.scene_tabs,
                    locale: input.locale,
                };
                let mut sink = LayerRowSink {
                    context_request: &mut changes.context_request,
                    scene_action: &mut changes.scene_action,
                };
                let interaction = show_layer_row(ui, params, &mut sink);
                if let Some(edit) = interaction.edit {
                    changes.layer_edits.push(edit);
                }
                changes.focused_layer_id =
                    interaction.focused_layer_id.or(changes.focused_layer_id);
                if interaction.drag_started {
                    changes.drag_started = input.scene_tabs.map(|tabs| LayerDragSource {
                        scene_id: tabs.active_scene_id,
                        layer_id: entry.id(),
                        label: label.clone(),
                        tint: entry.tint,
                    });
                }
            }
        });
}

fn layer_row_view(
    entry: &SceneMesh,
    contacts: &LayerContactRows<'_>,
    index: usize,
) -> LayerRowView {
    LayerRowView {
        visible: entry.visible,
        opacity: entry.opacity,
        tint: entry.tint,
        mesh: LayerRowMeshState {
            wireframe: entry.wireframe,
            face_editable: !entry.mesh.is_point_cloud() && entry.mesh.triangle_count() > 0,
            can_export: !entry.mesh.vertices().is_empty(),
        },
        color_display: LayerRowColorDisplay {
            show_vertex_colors: entry.show_vertex_colors,
            show_texture: entry.show_texture && entry.show_vertex_colors,
        },
        color_data: LayerRowColorData {
            has_color_data: entry.mesh.carries_color_data(),
            has_texture: entry.mesh.texture().is_some(),
        },
        contacts: LayerRowContacts {
            marked: contacts.marked.get(index).copied().unwrap_or(false),
            can_read: contacts.readable.get(index).copied().unwrap_or(false),
        },
        unverified_units_extent: (entry.import_units().confidence
            == occluview_core::UnitConfidence::Ambiguous)
            .then(|| entry.import_bbox().size().max_element()),
    }
}

struct SceneFooterChanges {
    tab_rects: Vec<(u64, egui::Rect)>,
    create_rect: Option<egui::Rect>,
    action: Option<LayerOverlaySceneAction>,
}

fn show_scene_footer_section(
    ui: &mut egui::Ui,
    inner_width: f32,
    scene_tabs: Option<&LayerSceneTabs<'_>>,
    locale: &LocaleManager,
    changes: &mut LayerOverlayChanges,
) {
    let Some(scene_tabs) = scene_tabs else {
        return;
    };
    let footer = show_scene_footer(ui, inner_width, scene_tabs, locale);
    changes.scene_tab_rects = footer.tab_rects;
    changes.scene_create_rect = footer.create_rect;
    if let Some(action) = footer.action {
        changes.scene_action = Some(action);
    }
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
    let tokens = ThemeTokens::from_ui(ui);
    let mut changes = SceneFooterChanges {
        tab_rects: Vec::with_capacity(scene_tabs.scenes.len()),
        create_rect: None,
        action: None,
    };

    ui.add_space(metrics::SPACE_XS);
    ui.separator();
    ui.add_space(metrics::SPACE_XS);
    let has_create_button = scene_tabs.can_create;
    let plus_width = if has_create_button {
        metrics::LAYER_SCENE_CREATE_WIDTH_PX
    } else {
        0.0
    };
    let gaps = if scene_tabs.scenes.is_empty() {
        0.0
    } else {
        metrics::SPACE_XS * scene_tabs.scenes.len() as f32
    };
    let tab_width = if scene_tabs.scenes.is_empty() {
        0.0
    } else {
        ((inner_width - plus_width - gaps).max(0.0) / scene_tabs.scenes.len() as f32).max(0.0)
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = metrics::SPACE_XS;
        for tab in scene_tabs.scenes {
            let selected = tab.id == scene_tabs.active_scene_id;
            let button = egui::Button::selectable(
                selected,
                egui::RichText::new(tab.name)
                    .size(metrics::FONT_CAPTION_PX)
                    .color(if selected {
                        tokens.text()
                    } else {
                        tokens.text_weak()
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
                egui::Button::new(egui::RichText::new("+").size(metrics::FONT_SUBTITLE_PX)),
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
    let tokens = ThemeTokens::from_ui(ui);
    let count_text = locale.tr_plural(message_id!("layers-count"), &[], &[("count", layer_count)]);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(locale.tr(message_id!("layers-title")))
                .color(tokens.text())
                .size(metrics::FONT_LABEL_PX)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(count_text)
                    .color(tokens.text_weak())
                    .size(metrics::FONT_SMALL_PX),
            );
        });
    });
}

fn show_header_separator(ui: &mut egui::Ui, inner_width: f32) {
    let tokens = ThemeTokens::from_ui(ui);
    ui.add_space(metrics::SPACE_XS);
    let y = ui.cursor().min.y;
    let left = ui.cursor().min.x;
    ui.painter().hline(
        egui::Rangef::new(left, left + inner_width),
        y,
        egui::Stroke::new(1.0_f32, tokens.hairline()),
    );
    ui.add_space(metrics::SPACE_XS);
}

#[cfg(test)]
mod tests;
