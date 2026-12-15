use eframe::egui;
use occluview_core::SceneMeshId;
use occluview_formats::units::{recommend_glb_scale, GlbScaleRecommendation};

use crate::i18n::{message_id, LocaleManager, MessageId};
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme;

use super::menu_row::{menu_item, menu_item_state, menu_title};
use super::{LayerOverlaySceneAction, LayerSceneTabs, CONTEXT_MENU_WIDTH_PX};

/// What the layer context menu needs about one layer.
// Independent per-layer menu flags, not a state machine; see SceneMesh.
#[expect(clippy::struct_excessive_bools)]
#[derive(Clone)]
pub(crate) struct LayerMenuTarget {
    /// Row label, shown elided as the menu title.
    pub(crate) label: String,
    pub(crate) index: usize,
    pub(crate) layer_id: SceneMeshId,
    pub(crate) visible: bool,
    pub(crate) wireframe: bool,
    pub(crate) face_editable: bool,
    pub(crate) can_export: bool,
    /// Scan colors shown instead of the flat neutral material.
    pub(crate) show_vertex_colors: bool,
    /// Effective texture display, already gated on `show_vertex_colors`.
    pub(crate) show_texture: bool,
    pub(crate) contacts: bool,
    /// Needs a visible triangle mesh and another visible triangle mesh in the scene.
    pub(crate) can_read_contacts: bool,
    /// The toggle is disabled on a plain uncolored scan.
    pub(crate) has_color_data: bool,
    pub(crate) has_texture: bool,
    /// Raw import extent when units still need an explicit choice.
    pub(crate) unverified_units_extent: Option<f32>,
}

/// Attach the layer context menu to a widget response (row controls / row body).
#[expect(clippy::too_many_arguments)]
pub(super) fn attach_layer_context_menu(
    response: egui::Response,
    target: &LayerMenuTarget,
    context_request: &mut Option<LayerContextRequest>,
    scene_tabs: Option<&LayerSceneTabs<'_>>,
    scene_action: &mut Option<LayerOverlaySceneAction>,
    locale: &LocaleManager,
) {
    response.context_menu(|ui| {
        show_layer_context_menu(ui, target, context_request, locale);
        if let Some(scene_tabs) = scene_tabs {
            show_layer_transfer_action(ui, target.layer_id, scene_tabs, scene_action, locale);
        }
    });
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
pub(crate) fn show_layer_context_menu(
    ui: &mut egui::Ui,
    target: &LayerMenuTarget,
    context_request: &mut Option<LayerContextRequest>,
    locale: &LocaleManager,
) {
    // Pin the width so a menu opened at a screen edge does not wrap labels.
    ui.set_min_width(CONTEXT_MENU_WIDTH_PX);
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
    ui.label(egui::RichText::new(locale.tr(message_id!("layer-units-unverified")))
        .color(ui_theme::ThemeTokens::from_ui(ui).warning()));
    let suggestion = match recommend_glb_scale(extent) {
        GlbScaleRecommendation::MetersToMillimeters =>
            message_id!("load-units-suggest-meters"),
        GlbScaleRecommendation::KeepAsMillimeters =>
            message_id!("load-units-suggest-millimeters"),
        GlbScaleRecommendation::Unclear =>
            message_id!("load-units-unclear"),
    };
    ui.label(locale.tr(suggestion));
    for (key, action) in [
        (message_id!("layer-units-use-mm"), LayerContextAction::ConfirmMillimeters),
        (message_id!("layer-units-use-meters"), LayerContextAction::ConfirmMeters),
    ] {
        if ui.button(locale.tr(key))
            .on_hover_text(locale.tr(message_id!("layer-units-source-scope")))
            .clicked()
        {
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
    let (colors_key, colors_icon) = if target.show_vertex_colors {
        (
            message_id!("layer-menu-hide-colors"),
            AppIcon::ScanColors,
        )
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
            target.has_color_data,
            LayerContextAction::ToggleShowVertexColors,
        )
        .selected(target.show_vertex_colors),
        context_request,
        locale,
    );
    if target.has_texture {
        let (texture_key, texture_icon) = if target.show_texture {
            (
                message_id!("layer-menu-disable-texture"),
                AppIcon::Texture,
            )
        } else {
            (
                message_id!("layer-menu-show-texture"),
                AppIcon::TextureOff,
            )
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
            .selected(target.show_texture),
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
            target.face_editable,
            LayerContextAction::EditMesh,
        ),
        (
            AppIcon::BridgeSplit,
            message_id!("layer-menu-split-bridge"),
            target.visible && target.face_editable,
            LayerContextAction::BridgeSplit,
        ),
        (
            AppIcon::Repair,
            message_id!("layer-menu-repair"),
            target.face_editable,
            LayerContextAction::RepairMesh,
        ),
        (
            AppIcon::FlipNormals,
            message_id!("layer-menu-flip-normals"),
            target.face_editable,
            LayerContextAction::InvertNormals,
        ),
        (
            AppIcon::Export,
            message_id!("layer-menu-export"),
            target.can_export,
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
    if target.contacts {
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
            target.can_read_contacts,
            LayerContextAction::Contacts,
        ),
        context_request,
        locale,
    );
    if !target.can_read_contacts {
        response
            .on_hover_text(locale.tr(message_id!("layer-menu-contacts-unavailable")));
    }
}

fn show_layer_actions(
    ui: &mut egui::Ui,
    target: &LayerMenuTarget,
    context_request: &mut Option<LayerContextRequest>,
    locale: &LocaleManager,
) {
    let wireframe_key = if target.wireframe {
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
        .selected(target.wireframe),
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
    const fn new(
        icon: AppIcon,
        key: MessageId,
        enabled: bool,
        action: LayerContextAction,
    ) -> Self {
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

