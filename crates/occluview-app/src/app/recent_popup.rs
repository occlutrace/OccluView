//! Recent-files dropdown menu that returns the open or clear action the operator picked.

use std::path::PathBuf;

use eframe::egui;

use crate::desktop::recent_files::RecentFiles;
use crate::files::{recent_scene_hover, recent_scene_label};
use crate::i18n::{LocaleManager, message_id};
use crate::ui::icons::AppIcon;
use crate::ui::theme;

/// Popup id of the recent-files menu; the version suffix scopes its egui state.
const RECENT_FILES_POPUP_ID: &str = "recent-files-dropdown-v1";

/// Id shared by the recent-files popup and its toolbar toggle state.
pub(super) fn recent_files_popup_id() -> egui::Id {
    egui::Id::new(RECENT_FILES_POPUP_ID)
}

/// Action chosen in the recent-files menu.
pub(super) enum RecentFilesAction {
    /// Open the stored scene from these files.
    Open(Vec<PathBuf>),
    /// Clear the recent-files list.
    Clear,
}

/// Show the recent-files menu for `trigger` and return the picked action.
/// A picked action also closes the menu; `None` means nothing was picked.
pub(super) fn show_recent_files_popup(
    trigger: &egui::Response,
    recent_files: &RecentFiles,
    locale: &LocaleManager,
) -> Option<RecentFilesAction> {
    let action = egui::Popup::from_toggle_button_response(trigger)
        .id(recent_files_popup_id())
        .sense(theme::SURFACE_SENSE)
        .align(egui::RectAlign::BOTTOM_START)
        .align_alternatives(&[])
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(theme::menu_frame(theme::ThemeTokens::from_context(
            &trigger.ctx,
        )))
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for entry in recent_files.entries() {
                if theme::menu_item(
                    ui,
                    Some(AppIcon::Open),
                    &recent_scene_label(entry),
                    true,
                    None,
                )
                .on_hover_text(recent_scene_hover(entry))
                .clicked()
                {
                    return Some(RecentFilesAction::Open(entry.paths().to_vec()));
                }
            }
            ui.separator();
            theme::menu_item(
                ui,
                Some(AppIcon::Delete),
                &locale.tr(message_id!("recent-clear")),
                true,
                None,
            )
            .clicked()
            .then_some(RecentFilesAction::Clear)
        })
        .and_then(|response| response.inner);
    if action.is_some() {
        egui::Popup::close_id(&trigger.ctx, recent_files_popup_id());
    }
    action
}
