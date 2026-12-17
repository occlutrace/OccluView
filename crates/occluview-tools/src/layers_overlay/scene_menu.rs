//! Whole-scene context menu for empty viewport space. Right-clicking a mesh
//! opens the layer menu instead.

use eframe::egui;

use crate::i18n::{LocaleManager, message_id};
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, metrics};

use super::CONTEXT_MENU_WIDTH_PX;
use super::menu_row::menu_item;

/// Command chosen from the empty-viewport context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneContextAction {
    /// Save the visible layers as one posed scene file.
    SaveScene,
    /// Save each visible layer to its own file.
    SaveEachLayer,
    /// Return every layer to the identity pose.
    ResetPositions,
    /// Frame all visible layers in the viewport.
    FitView,
}

/// Show the scene menu; `has_layers` gates save and fit, `any_moved` gates reset.
pub fn show_scene_context_menu(
    ui: &mut egui::Ui,
    has_layers: bool,
    any_moved: bool,
    request: &mut Option<SceneContextAction>,
    locale: &LocaleManager,
) {
    let tokens = theme::ThemeTokens::from_ui(ui);
    ui.set_min_width(CONTEXT_MENU_WIDTH_PX);
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    ui.spacing_mut().item_spacing.y = metrics::SPACE_2XS;

    ui.add_space(metrics::SPACE_XS);
    ui.label(
        egui::RichText::new(locale.tr(message_id!("scene-menu-title")))
            .color(tokens.text_weak())
            .size(metrics::FONT_SMALL_PX),
    );
    ui.add_space(metrics::SPACE_2XS);
    ui.separator();

    let entries = [
        (
            AppIcon::Export,
            message_id!("scene-menu-save"),
            has_layers,
            SceneContextAction::SaveScene,
        ),
        (
            AppIcon::Export,
            message_id!("scene-menu-save-each"),
            has_layers,
            SceneContextAction::SaveEachLayer,
        ),
        (
            AppIcon::FlipNormals,
            message_id!("scene-menu-reset"),
            any_moved,
            SceneContextAction::ResetPositions,
        ),
        (
            AppIcon::FitView,
            message_id!("scene-menu-fit"),
            has_layers,
            SceneContextAction::FitView,
        ),
    ];

    for (position, (icon, key, enabled, action)) in entries.into_iter().enumerate() {
        // Save actions above, scene actions below.
        if position == 2 {
            ui.separator();
        }
        if menu_item(ui, icon, &locale.tr(key), enabled).clicked() {
            *request = Some(action);
            ui.close();
        }
    }
}
