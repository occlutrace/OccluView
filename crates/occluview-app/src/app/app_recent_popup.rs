use std::path::PathBuf;

use eframe::egui;

use crate::app_files::{recent_scene_hover, recent_scene_label};
use crate::desktop::recent_files::RecentFiles;
use crate::i18n::LocaleManager;

/// Popup id of the recent-files menu; the version suffix scopes its egui state.
const RECENT_FILES_POPUP_ID: &str = "recent-files-dropdown-v1";

pub(super) fn recent_files_popup_id() -> egui::Id {
    egui::Id::new(RECENT_FILES_POPUP_ID)
}

pub(super) enum RecentFilesAction {
    Open(Vec<PathBuf>),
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
        .align(egui::RectAlign::BOTTOM_START)
        .align_alternatives(&[])
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(220.0);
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
            ui.button(locale.tr(crate::i18n::message_id!("recent-clear")))
                .clicked()
                .then_some(RecentFilesAction::Clear)
        })
        .and_then(|response| response.inner);
    if action.is_some() {
        egui::Popup::close_id(&trigger.ctx, recent_files_popup_id());
    }
    action
}
