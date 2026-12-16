use occluview_core::{Mesh, SceneMesh};

use crate::app::workspace::commands::{LayerIds, SplitSide, TransferDestination};

use super::{app_with_layer, reserved_destination};

#[test]
fn rejected_preflights_do_not_leave_an_empty_auto_created_scene() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let original_layout = app.workspace.layout;
    let (destination, pane) = reserved_destination(&mut app);

    app.workspace.scenes[0].document.unsaved_sculpt_stroke = true;
    assert!(
        app.transfer_layers(
            source,
            TransferDestination::CreateBeside {
                scene: destination,
                pane,
                side: SplitSide::Left,
            },
            LayerIds::one(layer_id),
        )
        .is_err()
    );
    assert_eq!(app.workspace.scenes.len(), 1);
    assert_eq!(app.workspace.layout, original_layout);

    app.workspace.scenes[0].document.unsaved_sculpt_stroke = false;
    let unknown_layer = SceneMesh::new(Mesh::empty()).id();
    assert!(
        app.transfer_layers(
            source,
            TransferDestination::CreateBeside {
                scene: destination,
                pane,
                side: SplitSide::Left,
            },
            LayerIds::one(unknown_layer),
        )
        .is_err()
    );
    assert_eq!(app.workspace.scenes.len(), 1);
    assert_eq!(app.workspace.layout, original_layout);
    assert!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_id)
    );
}

#[test]
fn duplicate_layer_selection_is_rejected_without_creating_a_scene() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let original_layout = app.workspace.layout;
    let (destination, pane) = reserved_destination(&mut app);

    assert!(
        app.transfer_layers(
            source,
            TransferDestination::CreateBeside {
                scene: destination,
                pane,
                side: SplitSide::Left,
            },
            LayerIds::many(vec![layer_id, layer_id]),
        )
        .is_err()
    );
    assert_eq!(app.workspace.scenes.len(), 1);
    assert_eq!(app.workspace.layout, original_layout);
    assert!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_id)
    );
}
