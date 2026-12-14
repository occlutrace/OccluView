//! Workspace commands and the drag data that produces them.

use super::id::{PaneId, SceneKey};
use super::input::PaneTarget;
use super::layout::WorkspaceLayout;
use eframe::egui;
use occluview_core::SceneMeshId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SplitSide {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TransferDestination {
    Existing(SceneKey),
    CreateBeside {
        scene: SceneKey,
        pane: PaneId,
        side: SplitSide,
    },
}

/// Ordered, non-empty layer IDs for one workspace transfer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayerIds(Vec<SceneMeshId>);

impl LayerIds {
    #[must_use]
    pub(crate) fn one(id: SceneMeshId) -> Self {
        Self(vec![id])
    }

    #[must_use]
    pub(crate) fn as_slice(&self) -> &[SceneMeshId] {
        &self.0
    }
}

/// Drag data; geometry stays with the source scene until commit.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LayerDragPayload {
    pub(crate) source: SceneKey,
    pub(crate) layer: SceneMeshId,
    pub(crate) label: String,
    pub(crate) tint: [f32; 4],
}

/// Where a live layer drag would land; `rect` is the area to highlight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LayerDropTarget {
    SceneTab { key: SceneKey, rect: egui::Rect },
    NewScene { rect: egui::Rect },
    Pane { key: SceneKey, rect: egui::Rect },
    SplitEdge { side: SplitSide, rect: egui::Rect },
}

impl LayerDropTarget {
    pub(crate) fn rect(self) -> egui::Rect {
        match self {
            Self::SceneTab { rect, .. }
            | Self::NewScene { rect }
            | Self::Pane { rect, .. }
            | Self::SplitEdge { rect, .. } => rect,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WorkspaceCommand {
    RetryGraphics,
    /// Split `anchor`'s pane toward `side`; `scene` and `pane` are ids allocated for the new scene.
    CreateScene {
        anchor: SceneKey,
        scene: SceneKey,
        pane: PaneId,
        side: SplitSide,
    },
    Activate(PaneTarget),
    SetLayout(WorkspaceLayout),
    /// Request a scene close, subject to the unsaved-edit guard.
    CloseScene {
        scene: SceneKey,
    },
    /// Move `layers` out of `source`; a `CreateBeside` destination also creates its scene.
    Transfer {
        source: SceneKey,
        destination: TransferDestination,
        layers: LayerIds,
    },
    Undo {
        scene: SceneKey,
    },
    Redo {
        scene: SceneKey,
    },
}
