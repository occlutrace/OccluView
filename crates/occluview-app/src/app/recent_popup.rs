//! Recent-files dropdown menu that returns the open or clear action the operator picked.

use std::path::PathBuf;

use eframe::egui;

use crate::desktop::recent_files::RecentFiles;
use crate::files::{recent_scene_hover, recent_scene_label};
use crate::i18n::{LocaleManager, message_id};

/// Popup id of the recent-files menu; the version suffix scopes its egui state.
const RECENT_FILES_POPUP_ID: &str = "recent-files-dropdown-v1";

/// Minimum width of the recent-files popup menu in points.
const RECENT_FILES_POPUP_MIN_WIDTH: f32 = 220.0;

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
        .sense(crate::ui::theme::SURFACE_SENSE)
        .align(egui::RectAlign::BOTTOM_START)
        .align_alternatives(&[])
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(RECENT_FILES_POPUP_MIN_WIDTH);
            for entry in recent_files.entries() {
                if ui
                    .button(recent_scene_label(entry))
                    .on_hover_text(recent_scene_hover(entry))
                    .clicked()
                {
                    return Some(RecentFilesAction::Open(entry.paths().to_vec()));
                }
            }
            ui.separator();
            ui.button(locale.tr(message_id!("recent-clear")))
                .clicked()
                .then_some(RecentFilesAction::Clear)
        })
        .and_then(|response| response.inner);
    if action.is_some() {
        egui::Popup::close_id(&trigger.ctx, recent_files_popup_id());
    }
    action
}
