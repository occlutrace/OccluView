//! Dialog surfaces: the open-file entry, the error and unsaved-work dialogs, and the
//! About logo texture.

use eframe::egui;

use super::guard_dialog::{GuardDialogAction, GuardDialogSpec, show_guard_dialog};
use super::layer_export::SaveEditedLayersOutcome;
use super::state_ui::AppErrorAction;
use super::{OPEN_DIALOG_EXTENSIONS, SceneContext};
use crate::ui::app_chrome::load_app_logo_color_image;
use crate::ui::icons::AppIcon;
use crate::ui::theme;

/// Preferred error dialog width in points.
const ERROR_DIALOG_WIDTH: f32 = 540.0;
/// Preferred error dialog height in points.
const ERROR_DIALOG_HEIGHT: f32 = 340.0;
/// Font size of the error summary in points.
const ERROR_SUMMARY_FONT_SIZE: f32 = 13.5;
/// Vertical gap around the error details area in points.
const ERROR_DETAILS_SPACING: f32 = 8.0;
/// Vertical space reserved for the error details scroll area in points.
const ERROR_DETAILS_HEIGHT_RESERVE: f32 = 240.0;
/// Minimum height of the error details scroll area in points.
const ERROR_DETAILS_MIN_HEIGHT: f32 = 48.0;
/// Maximum height of the error details scroll area in points.
const ERROR_DETAILS_MAX_HEIGHT: f32 = 240.0;
/// Default row count of the read-only error details text area.
const ERROR_DETAILS_ROWS: usize = 8;
/// Vertical gap before the dialog action row in points.
const ERROR_FOOTER_SPACING: f32 = 4.0;

impl SceneContext<'_> {
    pub(super) fn app_logo_texture(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        if self.ui.app_logo.is_none()
            && let Some(color_image) = load_app_logo_color_image()
        {
            self.ui.app_logo = Some(ctx.load_texture(
                "occluview-app-logo",
                color_image,
                egui::TextureOptions::LINEAR,
            ));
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
        let headline =
            replace_guard_headline(&self.ui.locale, session_layer.as_deref(), edited_count);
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
            Some(GuardDialogAction::Save) => self.finish_guard_save(),
            Some(GuardDialogAction::Destructive) => self.finish_guard_discard(),
            Some(GuardDialogAction::Cancel) => self.ui.pending_replace_open = None,
            None => {}
        }
    }

    fn refuse_busy_guard_action(&mut self) -> bool {
        if self.document.edit_mode.is_busy() || self.sculpt_has_live_work() {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("edit-session-busy")),
            );
            true
        } else {
            false
        }
    }

    fn finish_guard_save(&mut self) {
        if self.refuse_busy_guard_action() {
            return;
        }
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

    fn finish_guard_discard(&mut self) {
        if self.refuse_busy_guard_action() {
            return;
        }
        if let Some(pending) = self.ui.pending_replace_open.take() {
            self.replace_paths_confirmed(&pending.paths, pending.source, pending.requested_at);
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
        let details_label = self.ui.locale.tr(crate::i18n::message_id!("error-details"));
        let modal = crate::ui::modal_surface::show_information_modal(
            ctx,
            egui::Id::new("occluview-error-dialog"),
            egui::vec2(ERROR_DIALOG_WIDTH, ERROR_DIALOG_HEIGHT),
            &close_label,
            |ui| {
                theme::dialog_header(ui, &error.title, AppIcon::Error);
                show_error_summary(ui, ctx, &error.summary);
                show_error_details(ui, ctx, &error.details, &details_label);
                let (footer_close, footer_retry) =
                    show_error_footer(ui, ctx, &error, &self.ui.locale, &close_label);
                close_clicked = footer_close;
                retry = footer_retry;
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

fn replace_guard_headline(
    locale: &crate::i18n::LocaleManager,
    session_layer: Option<&str>,
    edited_count: usize,
) -> String {
    if let Some(layer) = session_layer {
        locale.tr_with(
            crate::i18n::message_id!("guard-replace-headline-session"),
            &[("layer", layer)],
        )
    } else if edited_count <= 1 {
        locale.tr(crate::i18n::message_id!("guard-replace-headline-one"))
    } else {
        locale.tr_with(
            crate::i18n::message_id!("guard-replace-headline-many"),
            &[("count", &edited_count.to_string())],
        )
    }
}

fn show_error_summary(ui: &mut egui::Ui, ctx: &egui::Context, summary: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(summary)
                .strong()
                .size(ERROR_SUMMARY_FONT_SIZE)
                .color(theme::ThemeTokens::from_context(ctx).text()),
        )
        .wrap(),
    );
}

fn show_error_details(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    details_text: &str,
    details_label: &str,
) {
    ui.add_space(ERROR_DETAILS_SPACING);
    let mut details = details_text.to_owned();
    egui::ScrollArea::vertical()
        .id_salt("error-details")
        .max_height(
            (ctx.content_rect().height() - ERROR_DETAILS_HEIGHT_RESERVE)
                .clamp(ERROR_DETAILS_MIN_HEIGHT, ERROR_DETAILS_MAX_HEIGHT),
        )
        .show(ui, |ui| {
            let response = ui.add(
                egui::TextEdit::multiline(&mut details)
                    .desired_rows(ERROR_DETAILS_ROWS)
                    .desired_width(f32::INFINITY)
                    .interactive(false),
            );
            crate::ui::accessibility::read_only_text(&response, details_label, &details);
        });
}

fn show_error_footer(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    error: &crate::app::state_ui::AppErrorDialog,
    locale: &crate::i18n::LocaleManager,
    close_label: &str,
) -> (bool, bool) {
    let mut close_clicked = false;
    let mut retry_clicked = false;
    ui.add_space(ERROR_DETAILS_SPACING);
    ui.separator();
    ui.add_space(ERROR_FOOTER_SPACING);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui
            .add(theme::primary_button(
                theme::ThemeTokens::from_context(ctx),
                close_label,
            ))
            .clicked()
        {
            close_clicked = true;
        }
        if error.action == AppErrorAction::RetryGraphics
            && ui
                .button(locale.tr(crate::i18n::message_id!("error-retry-graphics")))
                .clicked()
        {
            retry_clicked = true;
        }
        if ui
            .button(locale.tr(crate::i18n::message_id!("error-copy-details")))
            .clicked()
        {
            ui.ctx().copy_text(error.details.clone());
        }
    });
    (close_clicked, retry_clicked)
}
