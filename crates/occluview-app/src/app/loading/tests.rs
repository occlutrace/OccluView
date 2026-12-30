#![allow(
    clippy::expect_used,
    reason = "Fixture setup asserts fixed test inputs with expect."
)]

use super::{native_drop_paths, reader_reserved_bytes, workspace_memory_error};
use crate::scene_loading::SceneLoadMode;
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug)]
struct NativeDroppedFile {
    path: PathBuf,
}

impl egui::DroppedFile for NativeDroppedFile {
    fn path(&self) -> &Path {
        &self.path
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("native path routing must not read dropped-file bytes".to_owned())
    }
}

fn native_drop(path: PathBuf) -> egui::DroppedFileHandle {
    Arc::new(NativeDroppedFile { path })
}

#[test]
fn native_drop_paths_preserve_backend_order() {
    let first = PathBuf::from("/cases/first.stl");
    let second = PathBuf::from("/cases/second.obj");
    let dropped = vec![native_drop(first.clone()), native_drop(second.clone())];

    assert_eq!(native_drop_paths(&dropped), vec![first, second]);
}

#[test]
fn commit_budget_uses_current_workspace_bytes_and_respects_replace_semantics() {
    /// Size of the scene being replaced in bytes.
    const REPLACED_SCENE_BYTES: u64 = 96;
    /// Size of the imported scene in bytes.
    const IMPORTED_SCENE_BYTES: u64 = 160;
    /// Bytes retained when the load started in the replace fixture.
    const RETAINED_AT_LOAD_START_BYTES: u64 = 128;
    /// Retained margin used for the over-budget replace fixture.
    const OVER_BUDGET_RETAINED_MARGIN: u64 = 8;
    /// Bytes over the limit produced by the over-budget replace fixture.
    const OVER_BUDGET_EXCESS_BYTES: u64 = 56;
    let limit = occluview_formats::SCENE_IMPORT_MEMORY_BUDGET_BYTES;
    let replaced_scene = REPLACED_SCENE_BYTES;
    let imported_scene = IMPORTED_SCENE_BYTES;

    let retained_when_load_started = limit - RETAINED_AT_LOAD_START_BYTES;
    assert!(
        workspace_memory_error(
            retained_when_load_started,
            replaced_scene,
            imported_scene,
            SceneLoadMode::Replace,
        )
        .is_none()
    );
    assert!(matches!(
        workspace_memory_error(
            limit - RETAINED_AT_LOAD_START_BYTES,
            replaced_scene,
            imported_scene,
            SceneLoadMode::Append,
        ),
        Some(occluview_formats::FormatError::MemoryBudgetExceeded { .. })
    ));

    assert!(matches!(
        workspace_memory_error(
            limit - OVER_BUDGET_RETAINED_MARGIN,
            replaced_scene,
            imported_scene,
            SceneLoadMode::Replace,
        ),
        Some(occluview_formats::FormatError::MemoryBudgetExceeded {
            estimated_bytes,
            limit: error_limit,
        }) if estimated_bytes == limit + OVER_BUDGET_EXCESS_BYTES && error_limit == limit
    ));
}

fn big_current_scene() -> occluview_core::Scene {
    use glam::Vec3;
    use occluview_core::{Mesh, Scene, SceneMesh, Vertex};

    let mut big_vertices = Vec::new();
    let mut big_indices = Vec::new();
    for column in 0..50u16 {
        for row in 0..40u16 {
            let x = f32::from(column);
            let y = f32::from(row);
            let base = u32::try_from(big_vertices.len()).expect("vertex index fits");
            big_vertices.push(Vertex::at(Vec3::new(x, y, 0.0)));
            big_vertices.push(Vertex::at(Vec3::new(x + 0.5, y, 0.0)));
            big_vertices.push(Vertex::at(Vec3::new(x, y + 0.5, 0.0)));
            big_indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
    }
    let mut current_scene = Scene::new();
    current_scene.add(SceneMesh::new(
        Mesh::new(Some("current".to_owned()), big_vertices, big_indices).expect("fixture mesh"),
    ));
    current_scene
}

/// A Replace whose post-commit workspace memory fits the import budget loads its
/// replacement, with the replaced scene excluded from the reader's retained bytes.
#[test]
fn replace_within_workspace_budget_is_not_refused() {
    use glam::Vec3;
    use occluview_core::{Mesh, Vertex};

    use crate::app::test_support::test_app;

    let limit = occluview_formats::SCENE_IMPORT_MEMORY_BUDGET_BYTES;
    let dir = std::env::temp_dir().join(format!("occluview-replace-budget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create fixture directory");
    let path = dir.join("replacement.stl");

    let replacement = Mesh::new(
        Some("replacement".to_owned()),
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("fixture mesh");
    occluview_formats::write::write_mesh_overwrite(
        &path,
        &replacement,
        occluview_formats::write::MeshWriteFormat::StlBinary,
        occluview_formats::write::MeshWriteOptions::default(),
    )
    .expect("write fixture scan");

    let loaded_scene =
        occluview_formats::dispatch::read_files_with_memory_budget(std::slice::from_ref(&path), 0)
            .expect("fixture scan reads back");
    let imported_scene_bytes = loaded_scene.estimated_memory_bytes();

    let current_scene = big_current_scene();
    let replaced_scene_bytes = current_scene.estimated_memory_bytes();

    let retained_workspace_bytes = limit - 8;
    assert!(
        workspace_memory_error(
            retained_workspace_bytes,
            replaced_scene_bytes,
            imported_scene_bytes,
            SceneLoadMode::Replace,
        )
        .is_none(),
        "fixture precondition: the replacement fits the post-commit workspace budget"
    );

    let mut app = test_app("replace-budget");
    let mut context = app.active_context().expect("live scene");
    context.document.scene = Some(Arc::new(current_scene));
    context.document.current_paths = vec![path.clone()];
    context.workspace_retained_bytes =
        usize::try_from(retained_workspace_bytes).expect("budget fits usize");

    context.replace_paths(std::slice::from_ref(&path), "test");
    let ctx = egui::Context::default();
    let pending = context
        .loader
        .take_active_for_test(context.scene_key)
        .expect("Replace starts the loader");
    let loaded = pending
        .receiver
        .recv()
        .expect("the loader returns a result");
    context.apply_scene_load_result(pending, loaded, &ctx);
    assert!(!context.loader.is_busy(), "the Replace load settled");
    let summary = context
        .ui
        .app_error
        .as_ref()
        .map(|error| error.summary.clone());
    assert!(
        summary.is_none(),
        "a Replace that fits the remaining workspace budget must not be refused: {summary:?}"
    );
}

#[test]
fn a_replaced_scene_beyond_its_headroom_still_counts_while_the_file_is_read() {
    let limit = occluview_formats::SCENE_IMPORT_MEMORY_BUDGET_BYTES;
    let gib = 1_u64 << 30;
    assert_eq!(limit, 2 * gib);
    // Up to 1 GiB of the replaced scene leaves the reader's count: the peak stays under 3 GiB.
    assert_eq!(reader_reserved_bytes(limit, gib / 2), limit - gib / 2);
    // Of 1.5 GiB, the 0.5 GiB beyond that stays counted: 2 - 1.5 + 0.5.
    assert_eq!(reader_reserved_bytes(limit, gib + gib / 2), gib);
}

#[test]
fn queued_append_after_replace_is_budgeted_against_the_committed_scene() {
    use crate::app::test_support::{delivered_load_for, named_scene, test_app};
    use crate::scene_loading::SceneLoadRequest;
    use std::time::Duration;

    let limit = occluview_formats::SCENE_IMPORT_MEMORY_BUDGET_BYTES;
    let dir = std::env::temp_dir().join(format!("occluview-test-020-1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create fixture directory");
    let append_path = dir.join("append.stl");
    let append_mesh = occluview_core::Mesh::new(
        Some("append".to_owned()),
        vec![
            occluview_core::Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0)),
            occluview_core::Vertex::at(glam::Vec3::new(1.0, 0.0, 0.0)),
            occluview_core::Vertex::at(glam::Vec3::new(0.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("fixture mesh");
    occluview_formats::write::write_mesh_overwrite(
        &append_path,
        &append_mesh,
        occluview_formats::write::MeshWriteFormat::StlBinary,
        occluview_formats::write::MeshWriteOptions::default(),
    )
    .expect("write fixture scan");

    let mut app = test_app("020-1");
    let mut context = app.active_context().expect("live scene");
    context.document.scene = Some(Arc::new(big_current_scene()));
    context.workspace_retained_bytes = usize::try_from(limit).expect("budget fits usize");

    let pending = delivered_load_for(
        context.scene_key,
        context.document.content_revision,
        named_scene("replacement", 10.0),
        SceneLoadMode::Replace,
        "/cases/replacement.stl",
    );
    context.loader.enqueue(SceneLoadRequest {
        scene_key: context.scene_key,
        paths: vec![append_path],
        source: "drop",
        mode: SceneLoadMode::Append,
        content_revision_at_request: context.document.content_revision,
        dirty_at_request: false,
        requested_at: pending.requested_at + Duration::from_millis(1),
    });
    context.loader.install_active(pending);

    context.poll_scene_load(&egui::Context::default());

    let append = context
        .loader
        .take_active_for_test(context.scene_key)
        .expect("the queued Append starts after the Replace commits");
    let result = append.receiver.recv().expect("the loader returns a result");
    let failure = match result {
        Ok(_) => None,
        Err(error) => Some(format!("{error:#}")),
    };
    assert!(
        failure.is_none(),
        "after the Replace commits a small scene, the queued Append must be admitted against that workspace, not the pre-Replace 2 GiB snapshot: {failure:?}"
    );
}

#[test]
fn replace_drops_cached_geometry_of_the_replaced_scene() {
    use crate::app::test_support::{delivered_load_for, named_scene, test_app};

    let mut app = test_app("020-2");
    let mut context = app.active_context().expect("live scene");
    let old_scene = named_scene("old", 0.0);
    let old_entry = old_scene.meshes()[0].clone();
    context.document.scene = Some(Arc::new(old_scene));
    let align_cached = context.tools.align.geometry.local_positions(&old_entry);
    let contact_cached = context
        .tools
        .contacts
        .geometry_mut()
        .local_positions(&old_entry);
    assert_eq!(
        Arc::strong_count(&align_cached),
        2,
        "fixture: the align cache holds one clone"
    );
    assert_eq!(
        Arc::strong_count(&contact_cached),
        2,
        "fixture: the contact cache holds one clone"
    );
    drop(old_entry);

    let pending = delivered_load_for(
        context.scene_key,
        context.document.content_revision,
        named_scene("new", 10.0),
        SceneLoadMode::Replace,
        "/cases/new.stl",
    );
    let loaded = pending
        .receiver
        .recv()
        .expect("the loader result")
        .expect("a valid scene");
    context.apply_scene_load_result(pending, Ok(loaded), &egui::Context::default());

    assert_eq!(
        Arc::strong_count(&align_cached),
        1,
        "a committed Replace must drop the old scene's cached align geometry"
    );
    assert_eq!(
        Arc::strong_count(&contact_cached),
        1,
        "a committed Replace must drop the old scene's cached contact geometry"
    );
}

#[test]
fn pulse_expiry_keeps_the_raise_token_until_the_load_settles() {
    use crate::app::test_support::test_app;
    use std::time::{Duration, Instant};

    let mut app = test_app("020-3");
    let mut context = app.active_context().expect("live scene");
    context.platform.pending_raise_token = Some("launcher_TIME123".to_owned());
    context.ui.foreground_pulse_until = Some(
        Instant::now()
            .checked_sub(Duration::from_millis(1))
            .expect("past instant"),
    );

    context.finish_foreground_pulse_if_due(&egui::Context::default());

    assert_eq!(
        context.platform.pending_raise_token.as_deref(),
        Some("launcher_TIME123"),
        "the visual pulse ends before a slow load settles; dropping the activation token here loses the handoff's startup notification"
    );
}

#[test]
fn an_ignored_material_color_is_reported_once_per_load() {
    use crate::app::test_support::{delivered_load_for, named_scene, test_app};

    let mut app = test_app("material-color");
    let mut context = app.active_context().expect("live scene");
    let notice = context
        .ui
        .locale
        .tr(crate::i18n::message_id!("load-material-color-ignored"));
    for (ignored, expected) in [(true, Some(notice.as_str())), (false, None)] {
        let mut scene = occluview_core::Scene::new();
        scene.add(
            named_scene("scan", 0.0).meshes()[0]
                .clone()
                .with_ignored_material_color(ignored),
        );
        let pending = delivered_load_for(
            context.scene_key,
            context.document.content_revision,
            scene,
            SceneLoadMode::Append,
            "/cases/scan.obj",
        );
        let loaded = pending.receiver.recv().expect("the loader result");
        context.apply_scene_load_result(pending, loaded, &egui::Context::default());
        assert_eq!(context.scene_ui.status_message.as_deref(), expected);
    }
}
