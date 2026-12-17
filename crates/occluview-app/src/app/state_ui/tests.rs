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
