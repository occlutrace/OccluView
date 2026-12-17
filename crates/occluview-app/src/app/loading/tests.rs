use super::{native_drop_paths, workspace_memory_error};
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
