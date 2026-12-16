//! Tests for edit-mode dirty state and token completion transitions.

use super::super::*;

#[test]
fn edit_mode_tracks_dirty_state_and_discard_without_scene_indices() {
    let layer = LayerKey::new(42);
    let mut state = EditModeState::default();

    state.begin_clean(layer);
    assert_eq!(state.active_layer(), Some(layer));
    assert!(!state.is_dirty());

    state.mark_dirty();
    assert!(state.is_dirty());
    assert!(matches!(state, EditModeState::ActiveDirty { layer: active } if active == layer));

    state.reset_inactive();
    assert!(matches!(state, EditModeState::Inactive));
}

#[test]
fn busy_completion_ignores_stale_tokens_and_restores_dirty_state() {
    let layer = LayerKey::new(7);
    let token = EditSessionToken::new(100);
    let stale_token = EditSessionToken::new(101);
    let mut edit_state = EditModeState::default();

    edit_state.begin_clean(layer);
    edit_state.mark_dirty();
    assert!(edit_state.begin_busy(EditModeCommand::InvertNormals, token));
    assert!(edit_state.is_dirty());

    let stale_result = edit_state.finish_busy_success(stale_token, true);
    assert_eq!(stale_result, BusyFinish::Stale);
    assert!(matches!(
        edit_state,
        EditModeState::Busy {
            layer: active,
            token: active_token,
            ..
        } if active == layer && active_token == token
    ));

    let result = edit_state.finish_busy_success(token, false);
    assert_eq!(result, BusyFinish::Applied);
    assert!(matches!(edit_state, EditModeState::ActiveDirty { layer: active } if active == layer));
}

#[test]
fn busy_failure_enters_recoverable_error_for_matching_token() {
    let layer = LayerKey::new(3);
    let token = EditSessionToken::new(200);
    let mut state = EditModeState::default();

    state.begin_clean(layer);
    assert!(state.begin_busy(EditModeCommand::InvertNormals, token));
    assert_eq!(
        state.finish_busy_error(token, "failed".to_string()),
        BusyFinish::Applied
    );

    assert!(matches!(
        state,
        EditModeState::Error {
            layer: active,
            recoverable: true,
            ..
        } if active == layer
    ));
    assert!(state.clear_error());
    assert!(matches!(state, EditModeState::ActiveDirty { layer: active } if active == layer));
}

#[test]
fn completion_after_reset_reports_not_busy_and_keeps_inactive() {
    let layer = LayerKey::new(5);
    let token = EditSessionToken::new(300);
    let mut state = EditModeState::default();

    state.begin_clean(layer);
    assert!(state.begin_busy(EditModeCommand::InvertNormals, token));
    state.reset_inactive();

    assert_eq!(state.finish_busy_success(token, true), BusyFinish::NotBusy);
    assert_eq!(state, EditModeState::Inactive);
    assert_eq!(
        state.finish_busy_error(token, "failed".to_string()),
        BusyFinish::NotBusy
    );
    assert_eq!(state, EditModeState::Inactive);
}

#[test]
fn begin_clean_is_refused_while_busy() {
    let layer = LayerKey::new(6);
    let token = EditSessionToken::new(400);
    let mut state = EditModeState::default();

    state.begin_clean(layer);
    assert!(state.begin_busy(EditModeCommand::InvertNormals, token));
    assert!(!state.begin_clean(LayerKey::new(7)));

    assert!(matches!(
        state,
        EditModeState::Busy {
            layer: active,
            token: active_token,
            ..
        } if active == layer && active_token == token
    ));
}
