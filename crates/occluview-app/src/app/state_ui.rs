//! UI-owned state: dialogs, transient presentation, and the status line.
//! Domain code writes status text; only `expire_status_message` clears it.
//! Input routing gates on `modal_dialog_open` rather than listing dialogs.

use super::egui;
use super::information_dialog::InformationDialog;
use super::open_dialogs::OpenDialogs;
use super::workspace::id::SceneKey;
use super::workspace::input::{GestureOwner, PointerRoute};
use std::time::Instant;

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

#[allow(clippy::struct_excessive_bools)]
pub(super) struct UiState {
    pub(super) repaint_ctx: egui::Context,
    pub(super) scene_report_open: bool,
    pub(super) workspace_modal_open: bool,
    /// Shared display preferences require every scene's cached frame to redraw.
    pub(super) render_preferences_changed: bool,
    /// Runtime localizer; persisted preference lives in
    /// [`PersistenceState`](super::state_persistence::PersistenceState).
    pub(super) locale: crate::i18n::LocaleManager,
    /// Whether the native window title was synced to the catalog.
    pub(super) native_title_sent: bool,
    pub(super) app_error: Option<AppErrorDialog>,
    pub(super) information_dialog: InformationDialog,
    /// Whether a popup was open at frame start. `Popup::show` closes it before a
    /// live query would see it.
    pub(super) popup_open_at_frame_start: bool,

    pub(super) app_logo: Option<egui::TextureHandle>,
    pub(super) foreground_pulse_until: Option<Instant>,
    pub(super) viewport_orbit_cursor_grabbed: bool,
    pub(super) close_guard_open: bool,
    pub(super) close_confirmed: bool,
    pub(super) pending_replace_open: Option<PendingReplaceOpen>,
}

/// A replace-scene open request parked behind the unsaved-edit guard dialog.
#[derive(Clone)]
pub(super) struct PendingReplaceOpen {
    pub(super) scene_key: SceneKey,
    pub(super) paths: Vec<std::path::PathBuf>,
    pub(super) source: &'static str,
    /// Request time, so a finishing older load cannot overwrite a newer request.
    pub(super) requested_at: Instant,
}

/// Presentation that belongs to one scene and survives focus changes.
#[derive(Default)]
pub(super) struct SceneUiState {
    /// The empty-viewport card was clicked: open the native Open dialog once.
    pub(super) open_dialog_requested: bool,
    pub(super) status_message: Option<String>,
    pub(super) status_message_since: Option<Instant>,
    pub(super) status_message_snapshot: Option<String>,
    pub(super) repair_report: crate::repair_report::RepairReportDialog,
    /// A secondary-button gesture has moved far enough to count as a drag.
    pub(super) viewport_secondary_gesture_moved_since_press: bool,
    /// The viewport response the context menu was requested on, and whether it
    /// should open.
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
    /// Record the first blocked viewport press for each input-gate state.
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

    /// Expire transient status text after the shared display interval.
    pub(super) fn expire_status_message(&mut self, ctx: &egui::Context) {
        const STATUS_MESSAGE_TTL: std::time::Duration = std::time::Duration::from_secs(4);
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
    pub(super) fn new(repaint_ctx: egui::Context, locale: crate::i18n::LocaleManager) -> Self {
        Self {
            repaint_ctx,
            scene_report_open: false,
            workspace_modal_open: false,
            render_preferences_changed: false,
            locale,
            native_title_sent: false,
            app_error: None,
            information_dialog: InformationDialog::default(),
            popup_open_at_frame_start: false,
            app_logo: None,
            foreground_pulse_until: None,
            viewport_orbit_cursor_grabbed: false,
            close_guard_open: false,
            close_confirmed: false,
            pending_replace_open: None,
        }
    }

    /// Whether a modal dialog owns the keyboard. Tools ask this instead of
    /// listing dialogs, so Escape cannot reach a tool behind one.
    pub(super) fn modal_dialog_open(&self) -> bool {
        if self.workspace_modal_open {
            return true;
        }
        OpenDialogs {
            close_guard: self.close_guard_open,
            pending_replace: self.pending_replace_open.is_some(),
            error: self.app_error.is_some(),
            // Any popup, from the frame-start snapshot.
            any_popup: self.popup_open_at_frame_start,
            information_dialog: self.information_dialog.is_open(),
            scene_report: self.scene_report_open,
        }
        .any()
    }

    /// Accepted commands may originate inside a popup.
    pub(super) fn command_dialog_open(&self) -> bool {
        self.foreground_dialog_open() || self.information_dialog.is_open() || self.scene_report_open
    }

    /// A decision dialog takes precedence over informational content. The
    /// information route stays open so it can return afterwards.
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

    /// Push the catalog window title to the native window.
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
        let ui = UiState::new(
            egui::Context::default(),
            crate::i18n::LocaleManager::for_tests(),
        );
        let scene_ui = SceneUiState::default();

        assert!(!ui.modal_dialog_open());
        assert!(!ui.foreground_dialog_open());
        assert!(scene_ui.status_message.is_none());
    }
}
