//! UI-owned state: dialogs, transient presentation, and the status line.
//! Input routing asks `modal_dialog_open`, which builds `OpenDialogs` from the dialog flags.

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::i18n::LocaleManager;
use crate::repair_report::RepairReportDialog;

use super::information_dialog::InformationDialog;
use super::open_dialogs::OpenDialogs;
use super::workspace::id::SceneKey;
use super::workspace::input::{GestureOwner, PointerRoute};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) enum AppErrorAction {
    #[default]
    None,
    RetryGraphics,
}

#[derive(Clone)]
pub(super) struct AppErrorDialog {
    pub(super) title: String,
    pub(super) summary: String,
    pub(super) details: String,
    pub(super) action: AppErrorAction,
}

fn information_blocked_by_foreground(
    close_guard_open: bool,
    pending_replace_open: bool,
    app_error_open: bool,
) -> bool {
    close_guard_open || pending_replace_open || app_error_open
}

/// Dialog and presentation booleans, grouped to keep [`UiState`] compact.
#[derive(Default)]
pub(super) struct UiDialogFlags {
    pub(super) scene_report_open: bool,
    pub(super) workspace_modal_open: bool,
    pub(super) close_guard_open: bool,
    transient: UiTransientFlags,
}

/// Frame-scoped presentation booleans, grouped to keep [`UiState`] compact.
#[derive(Default)]
pub(super) struct UiTransientFlags {
    /// Shared display preferences require every scene's cached frame to redraw.
    pub(super) render_preferences_changed: bool,
    pub(super) popup_open_at_frame_start: bool,
    pub(super) viewport_orbit_cursor_grabbed: bool,
    input: UiInputFlags,
}

/// Title and close-confirmation booleans, grouped to keep [`UiState`] compact.
#[derive(Default)]
pub(super) struct UiInputFlags {
    pub(super) native_title_sent: bool,
    pub(super) close_confirmed: bool,
}

impl Deref for UiDialogFlags {
    type Target = UiTransientFlags;

    fn deref(&self) -> &Self::Target {
        &self.transient
    }
}

impl DerefMut for UiDialogFlags {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.transient
    }
}

impl Deref for UiTransientFlags {
    type Target = UiInputFlags;

    fn deref(&self) -> &Self::Target {
        &self.input
    }
}

impl DerefMut for UiTransientFlags {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.input
    }
}

/// Dialog, presentation flag, locale, and title-sync state shared by the app.
pub(super) struct UiState {
    pub(super) repaint_ctx: egui::Context,
    flags: UiDialogFlags,
    pub(super) locale: LocaleManager,
    pub(super) app_error: Option<AppErrorDialog>,
    pub(super) information_dialog: InformationDialog,

    pub(super) app_logo: Option<egui::TextureHandle>,
    pub(super) foreground_pulse_until: Option<Instant>,
    pub(super) pending_replace_open: Option<PendingReplaceOpen>,
}

impl Deref for UiState {
    type Target = UiDialogFlags;

    fn deref(&self) -> &Self::Target {
        &self.flags
    }
}

impl DerefMut for UiState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.flags
    }
}

/// A replace-scene open request parked behind the unsaved-edit guard dialog.
#[derive(Clone)]
pub(super) struct PendingReplaceOpen {
    pub(super) scene_key: SceneKey,
    pub(super) paths: Vec<PathBuf>,
    pub(super) source: &'static str,
    /// Request time, so a finishing older load cannot overwrite a newer request.
    pub(super) requested_at: Instant,
}

#[derive(Default)]
pub(super) struct SceneUiState {
    /// The empty-viewport card was clicked: open the native Open dialog once.
    pub(super) open_dialog_requested: bool,
    pub(super) status_message: Option<String>,
    status_message_since: Option<Instant>,
    status_message_snapshot: Option<String>,
    pub(super) repair_report: RepairReportDialog,
    pub(super) viewport_secondary_gesture_moved_since_press: bool,
    /// The viewport response the context menu was requested on, and whether it opens.
    pub(super) viewport_context_menu: Option<(egui::Response, bool)>,
    pub(super) layers_window_layer_count: Option<usize>,
    tool_gate_state: Option<ToolGateState>,
    tool_gate_logged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ToolGateState {
    pub(super) scene_key: SceneKey,
    pub(super) active_scene_key: SceneKey,
    pub(super) is_active: bool,
    pub(super) window_focused: bool,
    pub(super) modal_dialog_open: bool,
    pub(super) input_route: PointerRoute,
    pub(super) capture_owner: Option<GestureOwner>,
}

impl SceneUiState {
    pub(super) fn log_skipped_tool_input(&mut self, state: ToolGateState, pressed: bool) {
        if self.tool_gate_state != Some(state) {
            self.tool_gate_state = Some(state);
            self.tool_gate_logged = false;
        }
        if !pressed
            || self.tool_gate_logged
            || (state.is_active && state.window_focused && !state.modal_dialog_open)
        {
            return;
        }
        self.tool_gate_logged = true;
        let input_route = match state.input_route {
            PointerRoute::Target(_) => "Target",
            PointerRoute::Captured(_) => "Captured",
            PointerRoute::Suppressed => "Suppressed",
        };
        tracing::debug!(
            event = "viewport_tool_input_skipped",
            scene_id = state.scene_key.id.get(),
            scene_epoch = state.scene_key.epoch.get(),
            active_scene_id = state.active_scene_key.id.get(),
            active_scene_epoch = state.active_scene_key.epoch.get(),
            is_active = state.is_active,
            window_focused = state.window_focused,
            modal_dialog_open = state.modal_dialog_open,
            input_route,
            capture_present = state.capture_owner.is_some(),
            capture_scene_id = state.capture_owner.map_or(0, |owner| owner.target.scene.id.get()),
            capture_scene_epoch = state.capture_owner.map_or(0, |owner| owner.target.scene.epoch.get()),
            capture_owner = ?state.capture_owner,
            "viewport tool input skipped"
        );
    }

    /// Start the four-second lifetime when a different message appears; clear it when
    /// expired and repaint until then.
    pub(super) fn expire_status_message(&mut self, ctx: &egui::Context) {
        const STATUS_MESSAGE_TTL: Duration = Duration::from_secs(4);
        let now = Instant::now();
        if self.status_message != self.status_message_snapshot {
            self.status_message_snapshot = self.status_message.clone();
            self.status_message_since = self.status_message.as_ref().map(|_| now);
        }
        let Some(since) = self.status_message_since else {
            return;
        };
        let elapsed = now.saturating_duration_since(since);
        if elapsed >= STATUS_MESSAGE_TTL {
            self.status_message = None;
            self.status_message_snapshot = None;
            self.status_message_since = None;
        } else {
            ctx.request_repaint_after(STATUS_MESSAGE_TTL.saturating_sub(elapsed));
        }
    }
}

impl UiState {
    pub(super) fn new(repaint_ctx: egui::Context, locale: LocaleManager) -> Self {
        Self {
            repaint_ctx,
            flags: UiDialogFlags::default(),
            locale,
            app_error: None,
            information_dialog: InformationDialog::default(),
            app_logo: None,
            foreground_pulse_until: None,
            pending_replace_open: None,
        }
    }

    /// Whether any dialog, popup, or repair report owns the keyboard.
    pub(super) fn modal_dialog_open(&self) -> bool {
        if self.workspace_modal_open {
            return true;
        }
        OpenDialogs::default()
            .close_guard(self.close_guard_open)
            .pending_replace(self.pending_replace_open.is_some())
            .error(self.app_error.is_some())
            // Any popup, from the frame-start snapshot; a live query is too late.
            .any_popup(self.popup_open_at_frame_start)
            .information_dialog(self.information_dialog.is_open())
            .scene_report(self.scene_report_open)
            .any()
    }

    /// Whether a foreground decision dialog, information dialog, or repair report blocks commands.
    pub(super) fn command_dialog_open(&self) -> bool {
        self.foreground_dialog_open() || self.information_dialog.is_open() || self.scene_report_open
    }

    /// Whether a decision dialog is open: workspace modal, close guard, parked
    /// replace prompt, or app error. Informational dialogs yield to these.
    pub(super) fn foreground_dialog_open(&self) -> bool {
        if self.workspace_modal_open {
            return true;
        }
        information_blocked_by_foreground(
            self.close_guard_open,
            self.pending_replace_open.is_some(),
            self.app_error.is_some(),
        )
    }

    pub(super) fn sync_native_title(&mut self, ctx: &egui::Context) {
        if !self.native_title_sent {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.locale.window_title()));
            self.native_title_sent = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn information_route_yields_to_each_foreground_decision_dialog() {
        assert!(!information_blocked_by_foreground(false, false, false));
        assert!(information_blocked_by_foreground(true, false, false));
        assert!(information_blocked_by_foreground(false, true, false));
        assert!(information_blocked_by_foreground(false, false, true));
    }

    #[test]
    fn ui_state_starts_without_dialogs_and_scene_ui_without_status() {
        let ui = UiState::new(egui::Context::default(), LocaleManager::for_tests());
        let scene_ui = SceneUiState::default();

        assert!(!ui.modal_dialog_open());
        assert!(!ui.command_dialog_open());
        assert!(!ui.foreground_dialog_open());
        assert!(scene_ui.status_message.is_none());
    }

    #[test]
    fn status_message_expires_after_four_seconds() {
        let ctx = egui::Context::default();
        let mut scene_ui = SceneUiState {
            status_message: Some("saved".to_owned()),
            ..SceneUiState::default()
        };
        scene_ui.expire_status_message(&ctx);
        assert!(scene_ui.status_message_since.is_some());

        scene_ui.status_message_since = Some(
            Instant::now()
                .checked_sub(Duration::from_secs(5))
                .expect("the test clock is after the Unix epoch"),
        );
        scene_ui.expire_status_message(&ctx);

        assert!(scene_ui.status_message.is_none());
        assert!(scene_ui.status_message_snapshot.is_none());
        assert!(scene_ui.status_message_since.is_none());
    }

    #[test]
    fn dialog_predicates_track_each_input_owning_surface() {
        let mut ui = UiState::new(egui::Context::default(), LocaleManager::for_tests());
        assert_workspace_dialog_flags(&mut ui);
        assert_error_and_popup_dialog_flags(&mut ui);
    }

    fn assert_workspace_dialog_flags(ui: &mut UiState) {
        ui.workspace_modal_open = true;
        assert!(ui.modal_dialog_open());
        assert!(ui.command_dialog_open());
        assert!(ui.foreground_dialog_open());
        ui.workspace_modal_open = false;

        ui.close_guard_open = true;
        assert!(ui.modal_dialog_open());
        assert!(ui.command_dialog_open());
        assert!(ui.foreground_dialog_open());
        ui.close_guard_open = false;

        ui.pending_replace_open = Some(PendingReplaceOpen {
            scene_key: SceneKey::INITIAL,
            paths: Vec::new(),
            source: "test",
            requested_at: Instant::now(),
        });
        assert!(ui.modal_dialog_open());
        assert!(ui.command_dialog_open());
        assert!(ui.foreground_dialog_open());
        ui.pending_replace_open = None;
    }

    fn assert_error_and_popup_dialog_flags(ui: &mut UiState) {
        ui.app_error = Some(AppErrorDialog {
            title: String::new(),
            summary: String::new(),
            details: String::new(),
            action: AppErrorAction::None,
        });
        assert!(ui.modal_dialog_open());
        assert!(ui.command_dialog_open());
        assert!(ui.foreground_dialog_open());
        ui.app_error = None;

        ui.popup_open_at_frame_start = true;
        assert!(ui.modal_dialog_open());
        assert!(!ui.command_dialog_open());
        assert!(!ui.foreground_dialog_open());
        ui.popup_open_at_frame_start = false;

        ui.information_dialog = InformationDialog::About;
        assert!(ui.modal_dialog_open());
        assert!(ui.command_dialog_open());
        assert!(!ui.foreground_dialog_open());
        ui.information_dialog = InformationDialog::None;

        ui.scene_report_open = true;
        assert!(ui.modal_dialog_open());
        assert!(ui.command_dialog_open());
        assert!(!ui.foreground_dialog_open());
    }
}
