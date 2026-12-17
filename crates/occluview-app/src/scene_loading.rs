//! Scene load request, queue and policy types shared by the loader and the app.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use anyhow::Result;
use occluview_core::Scene;

use crate::app::workspace::id::SceneKey;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SceneLoadMode {
    Replace,
    Append,
}

pub(crate) struct SceneLoadRequest {
    pub(crate) scene_key: SceneKey,
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) source: &'static str,
    pub(crate) mode: SceneLoadMode,
    /// Content revision at the authorization boundary.
    pub(crate) content_revision_at_request: u64,
    pub(crate) dirty_at_request: bool,
    pub(crate) requested_at: Instant,
}

pub(crate) struct PendingSceneLoad {
    pub(crate) scene_key: SceneKey,
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) source: &'static str,
    pub(crate) mode: SceneLoadMode,
    pub(crate) started_at: Instant,
    pub(crate) receiver: Receiver<Result<Scene>>,
    /// A newer Replace is queued; this result must not be applied.
    pub(crate) superseded: bool,
    pub(crate) content_revision_at_request: u64,
    pub(crate) dirty_at_request: bool,
    pub(crate) requested_at: Instant,
}

/// A worker result detached from the decoder slot, still reserved.
pub(crate) struct DecodedSceneLoad {
    pub(crate) pending: PendingSceneLoad,
    pub(crate) result: Result<Scene>,
}

/// Whether a Replace result needs reconfirmation after later edits.
pub(crate) fn replace_result_requires_guard(
    authorized_revision: u64,
    current_revision: u64,
    dirty_at_authorization: bool,
    dirty_now: bool,
    edit_busy_now: bool,
) -> bool {
    edit_busy_now
        || (dirty_now && (authorized_revision != current_revision || !dirty_at_authorization))
}

pub(crate) fn combine_loaded_scene(
    existing_scene: Option<&Scene>,
    existing_paths: &[PathBuf],
    loaded_scene: Scene,
    loaded_paths: &[PathBuf],
) -> (Scene, Vec<PathBuf>) {
    let Some(existing_scene) = existing_scene else {
        return (loaded_scene, loaded_paths.to_vec());
    };

    let mut combined_scene = existing_scene.clone();
    combined_scene.append_scene(loaded_scene);

    let mut combined_paths = existing_paths.to_vec();
    combined_paths.extend_from_slice(loaded_paths);

    (combined_scene, combined_paths)
}

pub(crate) fn load_status_message(
    mode: SceneLoadMode,
    path_count: usize,
    locale: &crate::i18n::LocaleManager,
) -> String {
    let key = match mode {
        SceneLoadMode::Replace => crate::i18n::message_id!("load-opening"),
        SceneLoadMode::Append => crate::i18n::message_id!("load-adding"),
    };
    locale.tr_plural(key, &[], &[("count", path_count)])
}

#[cfg(test)]
mod tests;
