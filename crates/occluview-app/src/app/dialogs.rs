//! Dialog surfaces: the open-file entry, the error and unsaved-work dialogs, and the About logo texture.

use eframe::egui;

use super::guard_dialog::{show_guard_dialog, GuardDialogAction, GuardDialogSpec};
use super::layer_export::SaveEditedLayersOutcome;
use super::state_ui::AppErrorAction;
use super::{SceneContext, OPEN_DIALOG_EXTENSIONS};
use crate::ui::app_chrome::load_app_logo_color_image;
use crate::ui::icons::AppIcon;
use crate::ui::theme;

impl SceneContext<'_> {
    pub(super) fn app_logo_texture(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        if self.ui.app_logo.is_none() {
            if let Some(color_image) = load_app_logo_color_image() {
                self.ui.app_logo = Some(ctx.load_texture(
                    "occluview-app-logo",
                    color_image,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        self.ui.app_logo.as_ref()
    }

    pub(super) fn open_files_dialog(&mut self) {
        let filter = self
            .ui
            .locale
            .tr(crate::i18n::message_id!("dialog-filter-3d-files"));
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(&filter, OPEN_DIALOG_EXTENSIONS)
            .pick_files()
        {
            self.replace_paths(&paths, "open");
        }
    }

    pub(super) fn guard_pending_replace_open(&mut self, ctx: &egui::Context) {
        if self.ui.pending_replace_open.is_none() {
            return;
        }
        // The close guard takes precedence; the parked open waits.
        if self.ui.close_guard_open {
            return;
        }
        let session_layer = self.active_session_layer_label();
        let edited_count = self.document.unsaved_edit_layer_ids.len();
        let mut do_save = false;
        let mut do_discard = false;
        let mut do_cancel = false;
        let headline = if let Some(layer) = &session_layer {
            self.ui.locale.tr_with(
                crate::i18n::message_id!("guard-replace-headline-session"),
                &[("layer", layer.as_str())],
            )
        } else if edited_count <= 1 {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("guard-replace-headline-one"))
        } else {
            self.ui.locale.tr_with(
                crate::i18n::message_id!("guard-replace-headline-many"),
                &[("count", &edited_count.to_string())],
            )
        };
        let busy_note =
            (self.document.edit_mode.is_busy() || self.sculpt_has_live_work()).then(|| {
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("edit-session-busy"))
            });
        let response = show_guard_dialog(
            ctx,
            &self.ui.locale,
            GuardDialogSpec {
                id: "edit-in-progress-guard",
                title: &self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("guard-replace-title")),
                headline: &headline,
                note: busy_note.as_deref(),
                detail: &self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("guard-replace-detail")),
                destructive_label: &self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("guard-replace-destructive")),
            },
        );
        match response.action {
            Some(GuardDialogAction::Save) => do_save = true,
            Some(GuardDialogAction::Destructive) => do_discard = true,
            Some(GuardDialogAction::Cancel) => do_cancel = true,
            None => {}
        }

        if do_cancel {
            self.ui.pending_replace_open = None;
            return;
        }
        if self.document.edit_mode.is_busy() || self.sculpt_has_live_work() {
            if do_discard || do_save {
                self.scene_ui.status_message = Some(
                    self.ui
                        .locale
                        .tr(crate::i18n::message_id!("edit-session-busy")),
                );
            }
            return;
        }
        if do_discard {
            if let Some(pending) = self.ui.pending_replace_open.take() {
                self.replace_paths_confirmed(&pending.paths, pending.source, pending.requested_at);
            }
            return;
        }
        if do_save {
            match self.save_edited_layers_flow() {
                SaveEditedLayersOutcome::AllSaved | SaveEditedLayersOutcome::NothingToSave => {
                    if let Some(pending) = self.ui.pending_replace_open.take() {
                        self.replace_paths_confirmed(
                            &pending.paths,
                            pending.source,
                            pending.requested_at,
                        );
                    }
                }
                SaveEditedLayersOutcome::Aborted => {}
            }
        }
    }

    fn active_session_layer_label(&self) -> Option<String> {
        let id = self.document.edit_mode.session_layer_id()?;
        let scene = self.document.scene.as_ref()?;
        let index = scene.meshes().iter().position(|entry| entry.id() == id)?;
        Some(crate::layers_overlay::layer_label(
            &self.document.current_paths,
            &scene.meshes()[index],
            index,
            &self.ui.locale,
        ))
    }

    pub(super) fn show_error_dialog(&mut self, ctx: &egui::Context) {
        let Some(error) = self.ui.app_error.clone() else {
            return;
        };
        let mut close_clicked = false;
        let mut retry = false;
        let close_label = self.ui.locale.tr(crate::i18n::message_id!("error-close"));
        let modal = crate::ui::modal_surface::show_information_modal(
            ctx,
            egui::Id::new("occluview-error-dialog"),
            egui::vec2(540.0, 340.0),
            &close_label,
            |ui| {
                theme::dialog_header(ui, &error.title, AppIcon::Error);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&error.summary)
                            .strong()
                            .size(13.5)
                            .color(theme::ThemeTokens::from_context(ctx).text()),
                    )
                    .wrap(),
                );
                ui.add_space(8.0);
                let mut details = error.details.clone();
                let details_label = self.ui.locale.tr(crate::i18n::message_id!("error-details"));
                egui::ScrollArea::vertical()
                    .id_salt("error-details")
                    .max_height((ctx.content_rect().height() - 240.0).clamp(48.0, 240.0))
                    .show(ui, |ui| {
                        let response = ui.add(
                            egui::TextEdit::multiline(&mut details)
                                .desired_rows(8)
                                .desired_width(f32::INFINITY)
                                .interactive(false),
                        );
                        crate::ui::accessibility::read_only_text(
                            &response,
                            &details_label,
                            &details,
                        );
                    });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                let mut retry_clicked = false;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(theme::primary_button(
                            theme::ThemeTokens::from_context(ctx),
                            &close_label,
                        ))
                        .clicked()
                    {
                        close_clicked = true;
                    }
                    if error.action == AppErrorAction::RetryGraphics
                        && ui
                            .button(
                                self.ui
                                    .locale
                                    .tr(crate::i18n::message_id!("error-retry-graphics")),
                            )
                            .clicked()
                    {
                        retry_clicked = true;
                    }
                    if ui
                        .button(
                            self.ui
                                .locale
                                .tr(crate::i18n::message_id!("error-copy-details")),
                        )
                        .clicked()
                    {
                        ui.ctx().copy_text(error.details.clone());
                    }
                });
                if retry_clicked {
                    retry = true;
                }
            },
        );
        if crate::ui::modal_surface::explicit_dismiss(&modal, ctx) || close_clicked || retry {
            self.ui.app_error = None;
        }
        if retry {
            self.commands
                .push_back(super::workspace::commands::WorkspaceCommand::RetryGraphics);
            ctx.request_repaint();
        }
    }
}
