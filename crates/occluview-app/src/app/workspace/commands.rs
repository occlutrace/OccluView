//! Explicit commands accepted by the workspace coordinator.

use super::id::{PaneId, SceneKey};
use super::input::PaneTarget;
use super::layout::WorkspaceLayout;
use eframe::egui;
use occluview_core::SceneMeshId;

/// Which side of the anchor scene receives a newly created view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SplitSide {
    Left,
    Right,
}

/// An existing destination or one created with the move.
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

/// Where a drag would land if released now.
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

/// One user intent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WorkspaceCommand {
    /// Clear the graphics fault latch in every scene and retry drawing.
    RetryGraphics,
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
    /// Move `layers`, ordered and non-empty, from `source` to `destination`.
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
