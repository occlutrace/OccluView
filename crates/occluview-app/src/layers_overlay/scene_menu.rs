//! Whole-scene context menu for empty viewport space. Right-clicking a mesh
//! opens the layer menu instead.

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::ui_theme;

use super::layer_menu::menu_item;
use super::CONTEXT_MENU_WIDTH;

/// Command chosen from the empty-viewport context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SceneContextAction {
    SaveScene,
    SaveEachLayer,
    ResetPositions,
    FitView,
}

/// Show the scene menu; `has_layers` gates save and fit, `any_moved` gates reset.
pub(crate) fn show_scene_context_menu(
    ui: &mut egui::Ui,
    has_layers: bool,
    any_moved: bool,
    request: &mut Option<SceneContextAction>,
    locale: &crate::i18n::LocaleManager,
) {
    ui.set_min_width(CONTEXT_MENU_WIDTH);
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    ui.spacing_mut().item_spacing.y = 2.0;

    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(locale.tr(crate::i18n::message_id!("scene-menu-title")))
            .color(ui_theme::ThemeTokens::from_ui(ui).text_weak())
            .size(11.0),
    );
    ui.add_space(2.0);
    ui.separator();

    let entries = [
        (
            AppIcon::Export,
            crate::i18n::message_id!("scene-menu-save"),
            has_layers,
            SceneContextAction::SaveScene,
        ),
        (
            AppIcon::Export,
            crate::i18n::message_id!("scene-menu-save-each"),
            has_layers,
            SceneContextAction::SaveEachLayer,
        ),
        (
            AppIcon::FlipNormals,
            crate::i18n::message_id!("scene-menu-reset"),
            any_moved,
            SceneContextAction::ResetPositions,
        ),
        (
            AppIcon::FitView,
            crate::i18n::message_id!("scene-menu-fit"),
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
