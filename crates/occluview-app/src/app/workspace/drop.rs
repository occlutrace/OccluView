//! Native file drops and the drop-target dialog.

use std::path::PathBuf;

use eframe::egui::{self, vec2};

use crate::app::OccluViewApp;
use crate::app::loading::native_drop_paths;
use crate::app::workspace::id::SceneKey;
use crate::i18n::message_id;
use crate::ui::icons::AppIcon;
use crate::ui::modal_surface::{DialogSpec, show_dialog};
use crate::ui::theme::{self, ButtonKind};

/// Width of the workspace drop-target dialog in points.
const DROP_DIALOG_WIDTH: f32 = 380.0;
/// Height of the workspace drop-target dialog in points.
const DROP_DIALOG_HEIGHT: f32 = 180.0;

/// Dropped file paths this frame, skipping entries the backend left empty.
pub(super) fn dropped_paths(ctx: &egui::Context) -> Vec<PathBuf> {
    ctx.input(|input| native_drop_paths(&input.raw.dropped_files))
        .into_iter()
        .filter(|path| !path.as_os_str().is_empty())
        .collect()
}

impl OccluViewApp {
    pub(super) fn collect_native_drops(&mut self, ctx: &egui::Context) {
        let paths = dropped_paths(ctx);
        if paths.is_empty() {
            return;
        }
        if let Some(pending) = self.workspace.pending_drop.as_mut() {
            pending.extend(paths);
        } else {
            self.workspace.pending_drop = Some(paths);
        }
        self.enqueue_single_scene_drop();
    }

    /// Move queued paths into the scene at `key`; the paths are discarded when that scene is gone.
    fn enqueue_drop(&mut self, key: SceneKey) {
        let Some(paths) = self.workspace.pending_drop.take() else {
            return;
        };
        if let Some(mut scene) = self.scene_context(key) {
            scene.enqueue_dropped_paths(key, &paths);
        }
    }

    fn enqueue_single_scene_drop(&mut self) -> bool {
        if self.workspace.scenes.len() != 1 {
            return false;
        }
        let key = self.workspace.scenes[0].key;
        self.enqueue_drop(key);
        true
    }

    pub(super) fn show_workspace_dialogs(&mut self, ctx: &egui::Context) {
        if self.workspace.pending_drop.is_some() && !self.enqueue_single_scene_drop() {
            self.show_drop_target_dialog(ctx);
        }
        self.ui.workspace_modal_open = self.workspace.pending_drop_dialog();
    }

    fn show_drop_target_dialog(&mut self, ctx: &egui::Context) {
        let title = self.ui.locale.tr(message_id!("workspace-drop-title"));
        let description = self.ui.locale.tr(message_id!("workspace-drop-description"));
        let cancel = self.ui.locale.tr(message_id!("workspace-cancel"));
        let mut target = None;
        let mut cancel_drop = false;
        let modal = show_dialog(
            ctx,
            egui::Id::new("workspace-drop-target-dialog"),
            vec2(DROP_DIALOG_WIDTH, DROP_DIALOG_HEIGHT),
            DialogSpec {
                title: &title,
                icon: Some(AppIcon::SplitView),
                close_label: &cancel,
            },
            |ui| {
                ui.label(&description);
                for scene in self.workspace.summaries() {
                    let available = ui.available_width().max(1.0);
                    if theme::window_button_sized(
                        ui,
                        available,
                        None,
                        &scene.name,
                        ButtonKind::Quiet,
                        true,
                    )
                    .on_hover_text(&scene.name)
                    .clicked()
                    {
                        target = Some(scene.key);
                    }
                }
                let available = ui.available_width().max(1.0);
                ui.allocate_ui_with_layout(
                    vec2(available, theme::metrics::WINDOW_CONTROL_HEIGHT_PX),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if theme::quiet_button(ui, &cancel, true).clicked() {
                            cancel_drop = true;
                        }
                    },
                );
            },
        );
        if cancel_drop || modal.should_close() {
            self.workspace.pending_drop = None;
        } else if let Some(target) = target {
            self.enqueue_drop(target);
        }
    }
}
