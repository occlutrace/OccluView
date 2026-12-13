use super::commands::{LayerDragPayload, LayerDropTarget, WorkspaceCommand};
use super::history::{WorkspaceHistory, WorkspaceHistoryHandle};
use super::id::{IdAllocator, SceneId, SceneKey};
use super::input::{InputArbiter, PaneTarget};
use super::layout::WorkspaceLayout;
use super::session::{SceneSession, SceneSummary};
use crate::live_viewport::SharedLiveViewport;
use eframe::egui;
use std::collections::VecDeque;

pub(in crate::app) struct WorkspaceState {
    pub(in crate::app) history: WorkspaceHistoryHandle,
    pub(in crate::app) retired_frame_textures: Vec<egui::TextureHandle>,
    pub(in crate::app) scenes: Vec<SceneSession>,
    pub(in crate::app) ids: IdAllocator,
    pub(in crate::app) input: InputArbiter,
    pub(in crate::app) layout: WorkspaceLayout,
    pub(in crate::app) saved_split: Option<WorkspaceLayout>,
    pub(in crate::app) commands: VecDeque<WorkspaceCommand>,
    pub(in crate::app) layer_drag: Option<LayerDragPayload>,
    /// Destination the live layer drag resolved to last frame. Keeping it lets the
    /// highlight fade and survive a small outward movement at the edge band.
    pub(in crate::app) layer_drop_target: Option<LayerDropTarget>,
    pub(in crate::app) scene_tab_rects: Vec<(SceneKey, egui::Rect)>,
    pub(in crate::app) scene_create_rect: Option<egui::Rect>,
    pub(in crate::app) pending_drop: Option<Vec<std::path::PathBuf>>,
    pub(in crate::app) close_request: Option<CloseRequest>,
    pub(in crate::app) save_before_close_pending: bool,
}

#[derive(Clone, Debug)]
pub(in crate::app) enum CloseRequest {
    Scene(SceneKey),
    Window,
}

impl WorkspaceState {
    pub(in crate::app) fn new(viewport: Option<SharedLiveViewport>, name: String) -> Self {
        let (ids, key, pane) = IdAllocator::new_with_initial_scene();
        let history = WorkspaceHistory::shared(
            super::history::DEFAULT_HISTORY_COUNT,
            super::history::DEFAULT_HISTORY_BYTES,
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

    pub(in crate::app) fn active_id(&self) -> SceneId {
        self.input.active().scene.id
    }

    /// Whether a native drop still needs a scene choice: one scene receives it
    /// directly, two open the choose-a-scene dialog, which makes the workspace
    /// modal.
    pub(in crate::app) fn pending_drop_dialog(&self) -> bool {
        self.pending_drop.is_some() && self.scenes.len() > 1
    }

    pub(in crate::app) fn scene(&self, id: SceneId) -> Option<&SceneSession> {
        self.scenes.iter().find(|scene| scene.key.id == id)
    }

    pub(in crate::app) fn keys(&self) -> Vec<SceneKey> {
        self.scenes.iter().map(|scene| scene.key).collect()
    }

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
}
