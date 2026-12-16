//! Per-scene session state pairing identity with document, render, tool and presentation state.

use super::history::{DEFAULT_HISTORY_BYTES, DEFAULT_HISTORY_COUNT, WorkspaceHistoryHandle};
use super::id::{PaneId, SceneKey};
use super::input::PaneTarget;
use crate::app::state_document::DocumentState;
use crate::app::state_render::RenderState;
use crate::app::state_tool::ToolState;
use crate::app::state_ui::SceneUiState;
use crate::edit_mode::EditModeController;
use crate::live_viewport::SharedLiveViewport;

/// One open scene with its document, render, tool, and presentation state.
pub(in crate::app) struct SceneSession {
    pub(in crate::app) key: SceneKey,
    pub(in crate::app) pane: PaneId,
    pub(in crate::app) name: String,
    pub(in crate::app) document: DocumentState,
    pub(in crate::app) render: RenderState,
    pub(in crate::app) tools: ToolState,
    pub(in crate::app) presentation: SceneUiState,
    /// Set on user activity in a scene; undo keeps an auto-created destination that carries it.
    pub(in crate::app) preserve_on_transfer_undo: bool,
}

impl SceneSession {
    /// Create a session for `key` in `pane`, with an edit controller on `history`.
    pub(in crate::app) fn new(
        key: SceneKey,
        pane: PaneId,
        name: String,
        viewport: Option<SharedLiveViewport>,
        history: &WorkspaceHistoryHandle,
    ) -> Self {
        let mut document = DocumentState::new();
        document.edit_mode = EditModeController::new_for_scene(
            history.clone(),
            key,
            DEFAULT_HISTORY_COUNT,
            DEFAULT_HISTORY_BYTES,
        );
        Self {
            key,
            pane,
            name,
            document,
            render: RenderState::new(viewport),
            tools: ToolState::new(),
            presentation: SceneUiState::default(),
            preserve_on_transfer_undo: false,
        }
    }

    /// The `PaneTarget` naming this scene and pane.
    pub(in crate::app) fn target(&self) -> PaneTarget {
        PaneTarget {
            scene: self.key,
            pane: self.pane,
        }
    }
}

/// Cloneable identity and name of one open scene.
#[derive(Clone)]
pub(in crate::app) struct SceneSummary {
    pub(in crate::app) key: SceneKey,
    pub(in crate::app) pane: PaneId,
    pub(in crate::app) name: String,
}
