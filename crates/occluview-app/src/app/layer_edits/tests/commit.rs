//! Tests for [`super::super::commit_layer_edit`] and the shared busy refusal.

use occluview_core::CoreError;

use crate::app::state_document::DocumentState;
use crate::app::state_ui::{AppErrorDialog, SceneUiState};
use crate::edit_mode::{EditModeCommand, EditModeController};
use crate::i18n::LocaleManager;
use crate::layer_actions::LayerContextApply;

use super::super::{
    LayerEditCommit, LayerEditResolution, commit_layer_edit, refuse_busy_layer_edit,
};
use super::commit_scene;

fn owners() -> (
    DocumentState,
    SceneUiState,
    LocaleManager,
    Option<AppErrorDialog>,
) {
    (
        DocumentState::new(),
        SceneUiState::default(),
        LocaleManager::for_tests(),
        None,
    )
}

#[test]
fn commit_applied_change_marks_unsaved_stores_undo_and_notes_status() {
    let Some(scene) = commit_scene() else {
        panic!("commit fixture builds");
    };
    let (mut document, mut scene_ui, locale, mut app_error) = owners();
    let entry = scene.meshes()[0].clone();
    let layer_id = entry.id();
    let Some(token) = document
        .edit_mode
        .begin_layer_edit(&entry, EditModeCommand::CloseHoles)
    else {
        panic!("a fresh layer edit should begin");
    };

    commit_layer_edit(LayerEditCommit {
        document: &mut document,
        scene_ui: &mut scene_ui,
        locale: &locale,
        app_error: &mut app_error,
        token,
        layer_id,
        resolution: LayerEditResolution::Applied {
            changed: true,
            status: "Closed holes".to_string(),
        },
    });

    assert!(document.has_unsaved_mesh_edits());
    assert_eq!(document.edit_mode.undo_len(), 1);
    assert!(!document.edit_mode.is_busy());
    // Small mesh: the pre-op snapshot is kept, so no suffix is appended.
    assert_eq!(scene_ui.status_message.as_deref(), Some("Closed holes"));
    assert!(app_error.is_none());
}

#[test]
fn commit_noop_discards_snapshot_without_unsaved_or_dialog() {
    let Some(scene) = commit_scene() else {
        panic!("commit fixture builds");
    };
    let (mut document, mut scene_ui, locale, mut app_error) = owners();
    let entry = scene.meshes()[0].clone();
    let layer_id = entry.id();
    let Some(token) = document
        .edit_mode
        .begin_layer_edit(&entry, EditModeCommand::CloseHoles)
    else {
        panic!("a fresh layer edit should begin");
    };
    let clean_status = locale.tr(crate::i18n::message_id!("repair-clean-headline"));

    commit_layer_edit(LayerEditCommit {
        document: &mut document,
        scene_ui: &mut scene_ui,
        locale: &locale,
        app_error: &mut app_error,
        token,
        layer_id,
        resolution: LayerEditResolution::Applied {
            changed: false,
            status: clean_status.clone(),
        },
    });

    assert!(!document.has_unsaved_mesh_edits());
    assert_eq!(document.edit_mode.undo_len(), 0);
    assert!(!document.edit_mode.is_busy());
    assert_eq!(
        scene_ui.status_message.as_deref(),
        Some(clean_status.as_str())
    );
    assert!(app_error.is_none());
}

#[test]
fn commit_failure_finishes_error_and_opens_the_copyable_dialog() {
    let Some(scene) = commit_scene() else {
        panic!("commit fixture builds");
    };
    let (mut document, mut scene_ui, locale, mut app_error) = owners();
    let entry = scene.meshes()[0].clone();
    let layer_id = entry.id();
    let Some(token) = document
        .edit_mode
        .begin_layer_edit(&entry, EditModeCommand::CloseHoles)
    else {
        panic!("a fresh layer edit should begin");
    };

    commit_layer_edit(LayerEditCommit {
        document: &mut document,
        scene_ui: &mut scene_ui,
        locale: &locale,
        app_error: &mut app_error,
        token,
        layer_id,
        resolution: LayerEditResolution::Failed {
            error: CoreError::Geometry("boom".to_string()),
            layer_label: "scan".to_string(),
        },
    });

    assert!(!document.has_unsaved_mesh_edits());
    assert_eq!(document.edit_mode.undo_len(), 0);
    assert!(!document.edit_mode.is_busy());
    let status = scene_ui
        .status_message
        .as_deref()
        .expect("failure must notify");
    assert!(status.contains("Could not edit layer"));
    let dialog = app_error.as_ref().expect("failure must open the dialog");
    assert_eq!(dialog.title, "Could not edit layer");
    assert!(dialog.summary.contains("Could not edit layer"));
    assert!(dialog.details.contains("scan"));
    assert!(dialog.details.contains("boom"));
}

#[test]
fn commit_applied_change_without_history_notes_it_cannot_be_undone() {
    let Some(scene) = commit_scene() else {
        panic!("commit fixture builds");
    };
    let (mut document, mut scene_ui, locale, mut app_error) = owners();
    document.edit_mode = EditModeController::new(0, 0);
    let entry = scene.meshes()[0].clone();
    let layer_id = entry.id();
    let Some(token) = document
        .edit_mode
        .begin_layer_edit(&entry, EditModeCommand::CloseHoles)
    else {
        panic!("a fresh layer edit should begin");
    };

    commit_layer_edit(LayerEditCommit {
        document: &mut document,
        scene_ui: &mut scene_ui,
        locale: &locale,
        app_error: &mut app_error,
        token,
        layer_id,
        resolution: LayerEditResolution::Applied {
            changed: true,
            status: "Closed holes".to_string(),
        },
    });

    assert!(document.has_unsaved_mesh_edits());
    assert_eq!(document.edit_mode.undo_len(), 0);
    assert!(!document.edit_mode.is_busy());
    let expected = locale.tr_with(
        crate::i18n::message_id!("edit-locked-status"),
        &[("status", "Closed holes")],
    );
    assert_eq!(scene_ui.status_message.as_deref(), Some(expected.as_str()));
    assert!(app_error.is_none());
}

#[test]
fn busy_refusal_notifies_without_consuming_a_session() {
    let (_, mut scene_ui, locale, _) = owners();

    let apply: LayerContextApply = refuse_busy_layer_edit(&mut scene_ui, &locale);

    assert!(!apply.scene_changed);
    assert_eq!(
        scene_ui.status_message.as_deref(),
        Some("Layer edit already in progress")
    );
}
