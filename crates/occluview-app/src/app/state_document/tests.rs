use super::*;
use occluview_core::{Mesh, SceneMesh, Vertex};

fn layer_id() -> SceneMeshId {
    let mesh = Mesh::new(
        Some("unsaved-test".to_string()),
        vec![
            Vertex::at(glam::Vec3::new(-1.0, -1.0, 0.0)),
            Vertex::at(glam::Vec3::new(1.0, -1.0, 0.0)),
            Vertex::at(glam::Vec3::new(1.0, 1.0, 0.0)),
            Vertex::at(glam::Vec3::new(-1.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
    .expect("test mesh");
    SceneMesh::new(mesh).id()
}

#[test]
fn document_starts_empty_without_unsaved_edits() {
    let document = DocumentState::new();

    assert!(document.scene.is_none());
    assert!(!document.has_unsaved_mesh_edits());
}

#[test]
fn unsaved_tracking_round_trips_per_layer() {
    let mut document = DocumentState::new();
    let layer = layer_id();

    document.mark_mesh_edits_unsaved(layer);
    assert!(document.has_unsaved_mesh_edits());
    document.forget_unsaved_edits(&[layer]);
    assert!(!document.has_unsaved_mesh_edits());

    document.mark_mesh_edits_unsaved(layer);
    document.clear_unsaved_mesh_edits();
    assert!(!document.has_unsaved_mesh_edits());
}

#[test]
fn scene_clear_discards_captured_edit_metadata() {
    let mut document = DocumentState::new();
    document.current_paths = vec![PathBuf::from("stale.stl")];
    document.hidden_layer_stack = vec![layer_id()];
    document.capture_edit_metadata();

    document.clear_scene_content();
    document.clear_scene_paths();
    document.finish_scene_clear();

    let fresh_path = PathBuf::from("fresh.stl");
    document.current_paths = vec![fresh_path.clone()];
    document.capture_edit_metadata();
    document.restore_edit_metadata();

    assert_eq!(document.current_paths, vec![fresh_path]);
    assert!(document.hidden_layer_stack.is_empty());
}

#[test]
fn clearing_scene_content_clears_the_focused_layer() {
    let mut document = DocumentState::new();
    document.focused_layer_id = Some(layer_id());

    document.clear_scene_content();

    assert!(document.focused_layer_id.is_none());
}

#[test]
fn clearing_scene_content_clears_the_unsaved_drag_pose_marker() {
    let mut document = DocumentState::new();
    document.unsaved_drag_pose = true;

    document.clear_scene_content();

    assert!(!document.unsaved_drag_pose);
    assert!(!document.has_unsaved_mesh_edits());
}

#[test]
fn restore_edit_metadata_drops_session_departed_paths() {
    let mut document = DocumentState::new();
    let kept = layer_id();
    let session_only = layer_id();
    let kept_path = PathBuf::from("kept.stl");
    document
        .departed_layer_paths
        .insert(kept, kept_path.clone());
    document.capture_edit_metadata();

    document
        .departed_layer_paths
        .insert(session_only, PathBuf::from("session-only.stl"));

    document.restore_edit_metadata();

    assert_eq!(
        document.departed_layer_paths.get(&kept),
        Some(&kept_path),
        "the pre-session departed path must survive the restore"
    );
    assert!(
        !document.departed_layer_paths.contains_key(&session_only),
        "a path recorded only during the session must not survive the restore"
    );
}
