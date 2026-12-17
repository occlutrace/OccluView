use super::{available_focus, two_sessions_mut};
use crate::app::workspace::state::{SceneSession, WorkspaceState};
use occluview_core::{Mesh, Scene, SceneMesh};

#[test]
fn two_sessions_mut_returns_source_then_destination_for_both_index_orders() {
    let mut workspace = WorkspaceState::new(None, "first".to_owned());
    let key = workspace.ids.allocate_scene().expect("second scene key");
    let pane = workspace.ids.allocate_pane_id().expect("second pane id");
    let session = SceneSession::new(key, pane, "second".to_owned(), None, &workspace.history);
    workspace.scenes.push(session);

    let (source, destination) = two_sessions_mut(&mut workspace, 0, 1);
    assert_eq!(source.name, "first");
    assert_eq!(destination.name, "second");

    let (source, destination) = two_sessions_mut(&mut workspace, 1, 0);
    assert_eq!(source.name, "second");
    assert_eq!(destination.name, "first");
}

#[test]
fn available_focus_falls_back_to_the_first_layer() {
    let first = SceneMesh::new(std::sync::Arc::new(Mesh::empty()));
    let first_id = first.id();
    let mut scene = Scene::new();
    scene.add(first);
    scene.add(SceneMesh::new(std::sync::Arc::new(Mesh::empty())));
    let missing = SceneMesh::new(std::sync::Arc::new(Mesh::empty())).id();

    assert_eq!(available_focus(Some(first_id), &scene), Some(first_id));
    assert_eq!(available_focus(Some(missing), &scene), Some(first_id));
    assert_eq!(available_focus(None, &scene), Some(first_id));
    assert_eq!(available_focus(None, &Scene::new()), None);
}
