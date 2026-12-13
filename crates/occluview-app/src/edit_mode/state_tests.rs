#![allow(clippy::expect_used)]

use super::*;

#[test]
fn edit_mode_tracks_dirty_state_and_discard_without_scene_indices() {
    let layer = LayerKey::new(42);
    let mut state = EditModeState::default();

    assert_eq!(layer.get(), 42);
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

    assert_eq!(token.get(), 100);
    edit_state.begin_clean(layer);
    edit_state.mark_dirty();
    assert!(edit_state.begin_busy(EditModeCommand::InvertNormals, token));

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
            layer: Some(active),
            recoverable: true,
            ..
        } if active == layer
    ));
    assert!(state.clear_error());
    assert!(matches!(state, EditModeState::ActiveDirty { layer: active } if active == layer));
}
