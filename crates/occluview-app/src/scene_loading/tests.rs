#![allow(
    clippy::expect_used,
    reason = "Scene loading tests assert fixture setup and expected load results."
)]
use super::*;
use occluview_core::{Mesh, SceneMesh};
use std::path::Path;

#[test]
fn replace_supersedes_only_earlier_requests_for_its_scene() {
    let (sender, receiver) = std::sync::mpsc::channel();
    let first_key = SceneKey::from_raw_for_test(1, 1).expect("test scene key");
    let second_key = SceneKey::from_raw_for_test(2, 2).expect("test scene key");
    let mut coordinator = crate::app::workspace::loading::LoadCoordinator::default();
    coordinator.install_active(PendingSceneLoad {
        scene_key: first_key,
        paths: vec![PathBuf::from("first.stl")],
        source: "test",
        mode: SceneLoadMode::Replace,
        started_at: Instant::now(),
        receiver,
        superseded: false,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });
    coordinator.enqueue(SceneLoadRequest {
        scene_key: second_key,
        paths: vec![PathBuf::from("other-scene.stl")],
        source: "test",
        mode: SceneLoadMode::Append,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });
    for path in ["second.stl", "third.stl"] {
        coordinator.enqueue(SceneLoadRequest {
            scene_key: first_key,
            paths: vec![PathBuf::from(path)],
            source: "test",
            mode: SceneLoadMode::Replace,
            content_revision_at_request: 0,
            dirty_at_request: false,
            requested_at: Instant::now(),
        });
    }
    assert!(
        coordinator
            .active_load_for_test()
            .expect("active load")
            .superseded
    );
    assert_eq!(coordinator.queued_len(), 2);
    assert_eq!(
        coordinator
            .queued_for_test()
            .front()
            .map(|request| request.paths[0].as_path()),
        Some(Path::new("other-scene.stl"))
    );
    assert_eq!(
        coordinator
            .queued_for_test()
            .back()
            .map(|request| request.paths[0].as_path()),
        Some(Path::new("third.stl"))
    );
    assert!(sender.send(Ok(Scene::new())).is_ok());
    assert!(
        coordinator
            .active_load_for_test()
            .expect("active load")
            .receiver
            .try_recv()
            .is_ok()
    );
}

#[test]
fn replace_must_reconfirm_edits_made_after_authorization() {
    assert!(!replace_result_requires_guard(4, 4, false, false, false));
    assert!(replace_result_requires_guard(4, 5, false, true, false));
    assert!(!replace_result_requires_guard(4, 4, true, true, false));
    assert!(replace_result_requires_guard(4, 5, true, true, false));
    assert!(!replace_result_requires_guard(4, 5, true, false, false));
    assert!(replace_result_requires_guard(4, 4, false, false, true));
}

#[test]
fn combine_loaded_scene_appends_layers_and_paths() {
    let mut existing = Scene::new();
    existing.add(SceneMesh::new(Mesh::empty()));

    let mut loaded = Scene::new();
    loaded.add(SceneMesh::new(Mesh::empty()));
    loaded.add(SceneMesh::new(Mesh::empty()));

    let existing_paths = vec![PathBuf::from(r"C:\cases\upper.stl")];
    let loaded_paths = vec![
        PathBuf::from(r"C:\cases\lower.ply"),
        PathBuf::from(r"C:\cases\bite.glb"),
    ];

    let (combined, paths) =
        combine_loaded_scene(Some(&existing), &existing_paths, loaded, &loaded_paths);

    assert_eq!(combined.meshes().len(), 3);
    assert_eq!(
        paths,
        vec![
            PathBuf::from(r"C:\cases\upper.stl"),
            PathBuf::from(r"C:\cases\lower.ply"),
            PathBuf::from(r"C:\cases\bite.glb"),
        ]
    );
}

#[test]
fn combine_loaded_scene_without_existing_scene_returns_loaded_scene() {
    let mut loaded = Scene::new();
    loaded.add(SceneMesh::new(Mesh::empty()));
    let loaded_paths = vec![PathBuf::from(r"C:\cases\upper.stl")];

    let (combined, paths) = combine_loaded_scene(None, &[], loaded, &loaded_paths);

    assert_eq!(combined.meshes().len(), 1);
    assert_eq!(paths, loaded_paths);
}

#[test]
fn load_status_message_matches_mode_and_count() {
    // Interpolated counts carry Fluent bidi isolation marks by design.
    let locale = crate::i18n::LocaleManager::for_tests();
    assert_eq!(
        load_status_message(SceneLoadMode::Replace, 1, &locale),
        "Opening \u{2068}1\u{2069} file…"
    );
    assert_eq!(
        load_status_message(SceneLoadMode::Replace, 2, &locale),
        "Opening \u{2068}2\u{2069} files…"
    );
    assert_eq!(
        load_status_message(SceneLoadMode::Append, 1, &locale),
        "Adding \u{2068}1\u{2069} file…"
    );
    assert_eq!(
        load_status_message(SceneLoadMode::Append, 3, &locale),
        "Adding \u{2068}3\u{2069} files…"
    );
    let russian = {
        use crate::i18n::preference::UiLanguagePreference;
        let mut manager = crate::i18n::LocaleManager::for_tests();
        manager.set_preference(UiLanguagePreference::Explicit("ru"));
        manager
    };
    assert_eq!(
        load_status_message(SceneLoadMode::Replace, 1, &russian),
        "Открытие \u{2068}1\u{2069} файла…"
    );
    assert_eq!(
        load_status_message(SceneLoadMode::Replace, 2, &russian),
        "Открытие \u{2068}2\u{2069} файлов…"
    );
}
