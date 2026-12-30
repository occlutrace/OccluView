//! Layer context menu for layer, unit, material, mesh edit and contact actions.

use eframe::egui;
use occluview_core::SceneMeshId;
use occluview_formats::units::{GlbScaleRecommendation, recommend_glb_scale};

use crate::i18n::{LocaleManager, MessageId, message_id};
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, metrics};

use super::menu_row::{focus_first_row, menu_item, menu_item_state, menu_title, take_row_focus};
use super::{LayerOverlaySceneAction, LayerSceneTabs};

/// Mesh editing capabilities for one layer menu.
#[derive(Clone, Copy)]
pub struct LayerMenuMesh {
    /// Whether the layer is drawn as wireframe.
    pub wireframe: bool,
    /// Whether the layer has faces that can be edited.
    pub face_editable: bool,
    /// Whether the layer has geometry to export.
    pub can_export: bool,
}

/// Color display toggles for one layer menu.
#[derive(Clone, Copy)]
pub struct LayerMenuColorDisplay {
    /// Whether vertex colors are currently displayed.
    pub vertex_colors: bool,
    /// Whether the texture is currently displayed.
    pub texture: bool,
}

/// Available color data for one layer menu.
#[derive(Clone, Copy)]
pub struct LayerMenuColorData {
    /// Whether the layer has color data to show.
    pub colors: bool,
    /// Whether the layer has a texture to show.
    pub texture: bool,
}

/// Contact state for one layer menu.
#[derive(Clone, Copy)]
pub struct LayerMenuContacts {
    /// Whether the layer currently wears contact marks.
    pub marked: bool,
    /// Whether a contact reading can be opened for the layer.
    pub readable: bool,
}

/// What the layer context menu needs about one layer.
#[derive(Clone)]
pub struct LayerMenuTarget {
    /// Row label, shown elided as the menu title.
    pub label: String,
    /// Position of the layer in the scene mesh list.
    pub index: usize,
    /// Stable identity of the layer.
    pub layer_id: SceneMeshId,
    /// Whether the layer is currently visible.
    pub visible: bool,
    /// Mesh editing capabilities for the layer.
    pub mesh: LayerMenuMesh,
    /// Current color display toggles for the layer.
    pub color_display: LayerMenuColorDisplay,
    /// Color data available on the layer.
    pub color_data: LayerMenuColorData,
    /// Contact state for the layer menu.
    pub contacts: LayerMenuContacts,
    /// Raw import extent when units still need an explicit choice.
    pub unverified_units_extent: Option<f32>,
}

/// Collected outputs and layout inputs for one layer context menu.
pub(super) struct LayerMenuContext<'a> {
    pub(super) context_request: &'a mut Option<LayerContextRequest>,
    pub(super) scene_tabs: Option<&'a LayerSceneTabs<'a>>,
    pub(super) scene_action: &'a mut Option<LayerOverlaySceneAction>,
    pub(super) locale: &'a LocaleManager,
    /// Row rectangle, for a control that opens the menu from the keyboard.
    pub(super) keyboard_anchor: Option<egui::Rect>,
}

/// Attach the layer context menu to a widget response (row controls / row body).
pub(super) fn attach_layer_context_menu(
    response: egui::Response,
    target: &LayerMenuTarget,
    context: LayerMenuContext<'_>,
) {
    let LayerMenuContext {
        context_request,
        scene_tabs,
        scene_action,
        locale,
        keyboard_anchor,
    } = context;
    let popup_id = egui::Popup::default_response_id(&response);
    row_menu(&response, keyboard_anchor).show(|ui| {
        show_layer_context_menu(ui, target, context_request, locale);
        if let Some(scene_tabs) = scene_tabs {
            show_layer_transfer_action(ui, target.layer_id, scene_tabs, scene_action, locale);
        }
    });
    let ctx = &response.ctx;
    let from_keyboard = popup_id.with(KEYBOARD_ANCHOR);
    if ctx
        .data(|data| data.get_temp::<egui::Rect>(from_keyboard))
        .is_some()
        && !egui::Popup::is_id_open(ctx, popup_id)
    {
        ctx.data_mut(|data| data.remove::<egui::Rect>(from_keyboard));
        // Escape hands the focus back to the control that opened the menu.
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            response.request_focus();
        }
    }
}

/// Temp data: the row a keyboard-opened menu hangs from.
const KEYBOARD_ANCHOR: &str = "keyboard-anchor";

/// The context menu of `response`. Shift+F10 on the focused control opens it too, anchored at
/// its row instead of the pointer, with the first item focused.
fn row_menu(response: &egui::Response, keyboard_anchor: Option<egui::Rect>) -> egui::Popup<'_> {
    let ctx = &response.ctx;
    let popup_id = egui::Popup::default_response_id(response);
    let from_keyboard = popup_id.with(KEYBOARD_ANCHOR);
    let opening = response.has_focus()
        && keyboard_anchor.is_some()
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::F10));
    if let Some(anchor) = keyboard_anchor.filter(|_| opening) {
        ctx.data_mut(|data| data.insert_temp(from_keyboard, anchor));
        focus_first_row(ctx);
    }
    let menu = egui::Popup::context_menu(response).sense(theme::SURFACE_SENSE);
    let menu = menu.frame(theme::menu_frame(theme::ThemeTokens::from_context(ctx)));
    match ctx.data(|data| data.get_temp::<egui::Rect>(from_keyboard)) {
        Some(anchor) => menu
            .anchor(anchor)
            .open_memory(opening.then_some(egui::SetOpenCommand::Bool(true))),
        None => menu,
    }
}

fn show_layer_transfer_action(
    ui: &mut egui::Ui,
    layer_id: SceneMeshId,
    scene_tabs: &LayerSceneTabs<'_>,
    scene_action: &mut Option<LayerOverlaySceneAction>,
    locale: &LocaleManager,
) {
    let other_scene = scene_tabs
        .scenes
        .iter()
        .find(|scene| scene.id != scene_tabs.active_scene_id);
    let Some(destination) = other_scene else {
        if !scene_tabs.can_create {
            return;
        }
        ui.separator();
        let label = locale.tr(message_id!("workspace-layer-move-new-scene"));
        if menu_item(ui, AppIcon::MoveLayer, &label, true).clicked() {
            *scene_action = Some(LayerOverlaySceneAction::TransferToNew { layer_id });
            ui.close();
        }
        return;
    };

    ui.separator();
    let label = locale.tr_with(
        message_id!("workspace-layer-move-scene"),
        &[("scene", destination.name)],
    );
    if menu_item(ui, AppIcon::MoveLayer, &label, true).clicked() {
        *scene_action = Some(LayerOverlaySceneAction::Transfer {
            layer_id,
            scene_id: destination.id,
        });
        ui.close();
    }
}

/// Render the layer context menu. Used by the row-attached and viewport menus.
pub fn show_layer_context_menu(
    ui: &mut egui::Ui,
    target: &LayerMenuTarget,
    context_request: &mut Option<LayerContextRequest>,
    locale: &LocaleManager,
) {
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    ui.spacing_mut().item_spacing.y = 2.0;
    menu_title(ui, &target.label);
    ui.separator();
    if let Some(extent) = target.unverified_units_extent {
        show_unit_actions(ui, target, extent, context_request, locale);
        ui.separator();
    }
    show_material_actions(ui, target, context_request, locale);
    ui.separator();
    show_mesh_edit_actions(ui, target, context_request, locale);
    ui.separator();
    show_contact_actions(ui, target, context_request, locale);
    ui.separator();
    show_layer_actions(ui, target, context_request, locale);
}

fn show_unit_actions(
    ui: &mut egui::Ui,
    target: &LayerMenuTarget,
    extent: f32,
    request: &mut Option<LayerContextRequest>,
    locale: &LocaleManager,
) {
    ui.label(
        egui::RichText::new(locale.tr(message_id!("layer-units-unverified")))
            .size(metrics::WINDOW_SECONDARY_PX)
            .color(theme::ThemeTokens::from_ui(ui).warning()),
    );
    // The likely reading is marked on its button; the sentence behind it, and
    // what a confirmation reaches, are the tooltip.
    let (likely, suggestion) = match recommend_glb_scale(extent) {
        GlbScaleRecommendation::MetersToMillimeters => (
            Some(LayerContextAction::ConfirmMeters),
            message_id!("load-units-suggest-meters"),
        ),
        GlbScaleRecommendation::KeepAsMillimeters => (
            Some(LayerContextAction::ConfirmMillimeters),
            message_id!("load-units-suggest-millimeters"),
        ),
        GlbScaleRecommendation::Unclear => (None, message_id!("load-units-unclear")),
    };
    let hint = format!(
        "{}\n{}",
        locale.tr(suggestion),
        locale.tr(message_id!("layer-units-source-scope"))
    );
    for (key, action) in [
        (
            message_id!("layer-units-use-mm"),
            LayerContextAction::ConfirmMillimeters,
        ),
        (
            message_id!("layer-units-use-meters"),
            LayerContextAction::ConfirmMeters,
        ),
    ] {
        let mut label = locale.tr(key);
        if likely == Some(action) {
            label = locale.tr_with(message_id!("layer-units-likely"), &[("unit", &label)]);
        }
        let button = theme::menu_item(ui, None, &label, true, None).on_hover_text(&hint);
        take_row_focus(&button);
        if button.clicked() {
            *request = Some(LayerContextRequest {
                index: target.index,
                layer_id: target.layer_id,
                action,
            });
            ui.close();
        }
    }
}

fn show_material_actions(
    ui: &mut egui::Ui,
    target: &LayerMenuTarget,
    context_request: &mut Option<LayerContextRequest>,
    locale: &LocaleManager,
) {
    layer_menu_button(
        ui,
        target,
        MenuButton::new(
            AppIcon::Palette,
            message_id!("layer-menu-next-tint"),
            true,
            LayerContextAction::NextTint,
        ),
        context_request,
        locale,
    );
    let (colors_key, colors_icon) = if target.color_display.vertex_colors {
        (message_id!("layer-menu-hide-colors"), AppIcon::ScanColors)
    } else {
        (
            message_id!("layer-menu-show-colors"),
            AppIcon::ScanColorsOff,
        )
    };
    layer_menu_button(
        ui,
        target,
        MenuButton::new(
            colors_icon,
            colors_key,
            target.color_data.colors,
            LayerContextAction::ToggleShowVertexColors,
        )
        .selected(target.color_display.vertex_colors),
        context_request,
        locale,
    );
    if target.color_data.texture {
        let (texture_key, texture_icon) = if target.color_display.texture {
            (message_id!("layer-menu-disable-texture"), AppIcon::Texture)
        } else {
            (message_id!("layer-menu-show-texture"), AppIcon::TextureOff)
        };
        layer_menu_button(
            ui,
            target,
            MenuButton::new(
                texture_icon,
                texture_key,
                true,
                LayerContextAction::ToggleShowTexture,
            )
            .selected(target.color_display.texture),
            context_request,
            locale,
        );
    }
}

fn show_mesh_edit_actions(
    ui: &mut egui::Ui,
    target: &LayerMenuTarget,
    context_request: &mut Option<LayerContextRequest>,
    locale: &LocaleManager,
) {
    for (icon, key, enabled, action) in [
        (
            AppIcon::EditMesh,
            message_id!("layer-menu-mesh-editing"),
            target.visible && target.mesh.face_editable,
            LayerContextAction::EditMesh,
        ),
        (
            AppIcon::BridgeSplit,
            message_id!("layer-menu-split-bridge"),
            target.visible && target.mesh.face_editable,
            LayerContextAction::BridgeSplit,
        ),
        (
            AppIcon::Repair,
            message_id!("layer-menu-repair"),
            target.mesh.face_editable,
            LayerContextAction::RepairMesh,
        ),
        (
            AppIcon::FlipNormals,
            message_id!("layer-menu-flip-normals"),
            target.mesh.face_editable,
            LayerContextAction::InvertNormals,
        ),
        (
            AppIcon::Export,
            message_id!("layer-menu-export"),
            target.mesh.can_export,
            LayerContextAction::ExportLayer,
        ),
    ] {
        layer_menu_button(
            ui,
            target,
            MenuButton::new(icon, key, enabled, action),
            context_request,
            locale,
        );
    }
}

/// The occlusal contact reading, placed before the destructive entries.
fn show_contact_actions(
    ui: &mut egui::Ui,
    target: &LayerMenuTarget,
    context_request: &mut Option<LayerContextRequest>,
    locale: &LocaleManager,
) {
    if target.contacts.marked {
        layer_menu_button(
            ui,
            target,
            MenuButton::new(
                AppIcon::Contacts,
                message_id!("layer-menu-hide-contacts"),
                true,
                LayerContextAction::HideContacts,
            )
            .selected(true),
            context_request,
            locale,
        );
        return;
    }
    // Offered disabled rather than hidden; the reason goes on the response.
    let response = layer_menu_button(
        ui,
        target,
        MenuButton::new(
            AppIcon::Contacts,
            message_id!("layer-menu-contacts"),
            target.contacts.readable,
            LayerContextAction::Contacts,
        ),
        context_request,
        locale,
    );
    if !target.contacts.readable {
        response.on_hover_text(locale.tr(message_id!("layer-menu-contacts-unavailable")));
    }
}

fn show_layer_actions(
    ui: &mut egui::Ui,
    target: &LayerMenuTarget,
    context_request: &mut Option<LayerContextRequest>,
    locale: &LocaleManager,
) {
    let wireframe_key = if target.mesh.wireframe {
        message_id!("layer-menu-hide-wireframe")
    } else {
        message_id!("layer-menu-show-wireframe")
    };
    layer_menu_button(
        ui,
        target,
        MenuButton::new(
            AppIcon::Wireframe,
            wireframe_key,
            true,
            LayerContextAction::ToggleWireframe,
        )
        .selected(target.mesh.wireframe),
        context_request,
        locale,
    );
    layer_menu_button(
        ui,
        target,
        MenuButton::new(
            AppIcon::Trash,
            message_id!("layer-menu-remove"),
            true,
            LayerContextAction::Remove,
        ),
        context_request,
        locale,
    );
}

struct MenuButton {
    icon: AppIcon,
    key: MessageId,
    enabled: bool,
    action: LayerContextAction,
    selected: Option<bool>,
}

impl MenuButton {
    const fn new(icon: AppIcon, key: MessageId, enabled: bool, action: LayerContextAction) -> Self {
        Self {
            icon,
            key,
            enabled,
            action,
            selected: None,
        }
    }

    fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
}

fn layer_menu_button(
    ui: &mut egui::Ui,
    target: &LayerMenuTarget,
    button: MenuButton,
    context_request: &mut Option<LayerContextRequest>,
    locale: &LocaleManager,
) -> egui::Response {
    let response = menu_item_state(
        ui,
        button.icon,
        &locale.tr(button.key),
        button.enabled,
        button.selected,
    );
    if response.clicked() {
        *context_request = Some(LayerContextRequest {
            index: target.index,
            layer_id: target.layer_id,
            action: button.action,
        });
        ui.close();
    }
    response
}

#[cfg(test)]
mod tests;
