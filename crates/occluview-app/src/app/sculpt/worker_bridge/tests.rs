use crate::i18n::LocaleManager;
use crate::sculpt::worker::SculptFailure;

#[test]
fn a_terminal_failure_raises_the_error_dialog() {
    let locale = LocaleManager::for_tests();
    let failure = SculptFailure::WorkerStatePoisoned;
    let dialog = super::sculpt_failure_dialog(&locale, &failure);

    assert_eq!(
        dialog.title,
        locale.tr(crate::i18n::message_id!("sculpt-failed-title"))
    );
    let detail = super::describe_sculpt_failure(&locale, &failure);
    assert!(
        dialog.summary.contains(&detail),
        "the summary must carry the typed reason: {}",
        dialog.summary
    );
    assert!(
        dialog.details.contains(&detail),
        "the copyable details must carry the failure for a case record"
    );
}

#[test]
fn failure_details_use_the_localized_title() {
    let locale = LocaleManager::for_tests();
    let dialog = super::sculpt_failure_dialog(&locale, &SculptFailure::WorkerStatePoisoned);
    assert!(
        dialog.details.starts_with(&dialog.title),
        "details must start with the localized title"
    );
    assert!(
        !dialog.details.contains("Sculpt worker stopped"),
        "details must not hard-code an untranslated heading"
    );
}

#[test]
fn pending_session_finish_keeps_pending_history() {
    use std::sync::Arc;

    use glam::Vec3;
    use occluview_core::{Mesh, Vertex};

    use crate::edit_mode::{BusyFinish, EditModeCommand};

    use super::super::test_support::{
        app_with_a_live_stroke, layer_mesh, pump_sculpt_worker_until_idle,
    };

    let (mut app, layer_id) = app_with_a_live_stroke("app-27-pending-history");
    let before = layer_mesh(&app, layer_id);
    let token = {
        let scene = app.workspace.scenes[0]
            .document
            .scene
            .clone()
            .expect("scene");
        let entry = scene
            .meshes()
            .iter()
            .find(|entry| entry.id() == layer_id)
            .expect("layer");
        app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_layer_edit(entry, EditModeCommand::Sculpt)
            .expect("an edit step starts")
    };
    let replacement = Arc::new(
        Mesh::new(
            Some("replacement".to_string()),
            vec![
                Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
                Vertex::at(Vec3::new(2.0, 0.0, 0.0)),
                Vertex::at(Vec3::new(1.0, 1.0, 0.0)),
            ],
            vec![0, 1, 2],
        )
        .expect("replacement mesh"),
    );
    {
        let scene_arc = app.workspace.scenes[0]
            .document
            .scene
            .as_mut()
            .expect("scene");
        let scene = Arc::make_mut(scene_arc);
        let entry = scene
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == layer_id)
            .expect("layer");
        let updated = entry.with_mesh(Arc::clone(&replacement));
        *entry = updated;
    }
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .finish_layer_edit_success(token),
        BusyFinish::Applied
    );

    app.workspace.scenes[0].tools.sculpt.finish_requested = true;
    app.workspace.scenes[0].tools.sculpt.pending_history = Some(false);

    pump_sculpt_worker_until_idle(&mut app);

    let after = layer_mesh(&app, layer_id);
    assert_eq!(
        after.vertices(),
        before.vertices(),
        "the pending Undo must run after the sculpt work settles, even with a session finish pending"
    );
}
