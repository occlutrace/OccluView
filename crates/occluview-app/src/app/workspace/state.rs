//! The workspace container: open scenes, pane layout, input ownership, and shared history.

use std::collections::VecDeque;
use std::path::PathBuf;

use eframe::egui;

use crate::live_viewport::SharedLiveViewport;
use super::commands::{LayerDragPayload, LayerDropTarget, WorkspaceCommand};
use super::history::{
    WorkspaceHistory, WorkspaceHistoryHandle, DEFAULT_HISTORY_BYTES, DEFAULT_HISTORY_COUNT,
};
use super::id::{IdAllocator, PaneId, SceneId, SceneKey};
use super::input::{InputArbiter, PaneTarget};
use super::layout::{DEFAULT_RATIO, WorkspaceLayout};
pub(in crate::app) use super::session::{SceneSession, SceneSummary};

/// Every open scene plus the workspace-wide state that outlives them:
/// one shared history journal, the pane layout, input ownership, and queued commands.
pub(in crate::app) struct WorkspaceState {
    pub(in crate::app) history: WorkspaceHistoryHandle,
    /// Textures of closed scenes, kept alive until the next frame starts.
    pub(in crate::app) retired_frame_textures: Vec<egui::TextureHandle>,
    pub(in crate::app) scenes: Vec<SceneSession>,
    pub(in crate::app) ids: IdAllocator,
    pub(in crate::app) input: InputArbiter,
    pub(in crate::app) layout: WorkspaceLayout,
    /// Last split layout, restored when a single pane returns to two.
    pub(in crate::app) saved_split: Option<WorkspaceLayout>,
    pub(in crate::app) commands: VecDeque<WorkspaceCommand>,
    pub(in crate::app) layer_drag: Option<LayerDragPayload>,
    /// Target painted this frame; kept after the drag ends so the highlight can fade.
    pub(in crate::app::workspace) layer_drop_target: Option<LayerDropTarget>,
    pub(in crate::app) scene_tab_rects: Vec<(SceneKey, egui::Rect)>,
    pub(in crate::app) scene_create_rect: Option<egui::Rect>,
    pub(in crate::app) pending_drop: Option<Vec<PathBuf>>,
    pub(in crate::app) close_request: Option<CloseRequest>,
    pub(in crate::app) save_before_close_pending: bool,
}

/// Close request for one scene or the whole window.
#[derive(Clone, Debug)]
pub(in crate::app) enum CloseRequest {
    Scene(SceneKey),
    Window,
}

impl WorkspaceState {
    /// Create a workspace with one open scene in a single pane.
    pub(in crate::app) fn new(viewport: Option<SharedLiveViewport>, name: String) -> Self {
        let (ids, key, pane) = IdAllocator::new_with_initial_scene();
        let history = WorkspaceHistory::shared(
            DEFAULT_HISTORY_COUNT,
            DEFAULT_HISTORY_BYTES,
        );
        Self {
            scenes: vec![SceneSession::new(key, pane, name, viewport, &history)],
            history,
            retired_frame_textures: Vec::new(),
            ids,
            input: InputArbiter::new(PaneTarget { scene: key, pane }),
            layout: WorkspaceLayout::single(pane),
            saved_split: None,
            commands: VecDeque::new(),
            layer_drag: None,
            layer_drop_target: None,
            scene_tab_rects: Vec::new(),
            scene_create_rect: None,
            pending_drop: None,
            close_request: None,
            save_before_close_pending: false,
        }
    }

    /// Scene id of the active input target.
    pub(in crate::app) fn active_id(&self) -> SceneId {
        self.input.active().scene.id
    }

    /// Whether a native drop still needs a scene choice: a single scene receives it;
    /// two or more open the modal chooser.
    pub(super) fn pending_drop_dialog(&self) -> bool {
        self.pending_drop.is_some() && self.scenes.len() > 1
    }

    /// Session for scene id `id`, or `None` when no open scene has it.
    pub(in crate::app) fn scene(&self, id: SceneId) -> Option<&SceneSession> {
        self.scenes.iter().find(|scene| scene.key.id == id)
    }

    /// Keys of every open scene in insertion order.
    pub(in crate::app) fn keys(&self) -> Vec<SceneKey> {
        self.scenes.iter().map(|scene| scene.key).collect()
    }

    /// Scene summaries in pane order: the left pane's scenes first, then insertion order
    /// within a pane. A single layout takes the order from `saved_split` when one exists.
    pub(in crate::app) fn summaries(&self) -> Vec<SceneSummary> {
        let mut summaries: Vec<_> = self
            .scenes
            .iter()
            .map(|scene| SceneSummary {
                key: scene.key,
                pane: scene.pane,
                name: scene.name.clone(),
            })
            .collect();
        let split = match self.layout {
            WorkspaceLayout::SideBySide { .. } => Some(self.layout),
            WorkspaceLayout::Single { .. } => self.saved_split,
        };
        if let Some(WorkspaceLayout::SideBySide { left, .. }) = split {
            summaries.sort_by_key(|scene| scene.pane != left);
        }
        summaries
    }

    /// Split showing the first two scenes, or single when fewer exist.
    pub(super) fn default_split(&self) -> WorkspaceLayout {
        let Some(left) = self.scenes.first() else {
            return WorkspaceLayout::single(PaneId::INITIAL);
        };
        let Some(right) = self.scenes.get(1) else {
            return WorkspaceLayout::single(left.pane);
        };
        WorkspaceLayout::SideBySide {
            left: left.pane,
            right: right.pane,
            ratio: DEFAULT_RATIO,
        }
    }
}
