//! Explicit commands accepted by the workspace coordinator.
//!
//! Scene and pane commands name their target and are validated against live
//! keys before any mutation. Workspace-wide commands (retry graphics, set
//! layout) need no identity.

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

/// A destination that is either already live or created atomically with a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TransferDestination {
    Existing(SceneKey),
    /// Create a pane beside `scene` as part of the move.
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

/// Opaque drag data; geometry stays with the source scene until commit. Label
/// and tint are display-only snapshots taken at drag start.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LayerDragPayload {
    pub(crate) source: SceneKey,
    pub(crate) layer: SceneMeshId,
    pub(crate) label: String,
    pub(crate) tint: [f32; 4],
}

/// Where a drag would land if released now. Preview and drop use the same
/// resolution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LayerDropTarget {
    /// An existing scene tab in the workspace footer.
    SceneTab { key: SceneKey, rect: egui::Rect },
    /// The footer's create-scene button.
    NewScene { rect: egui::Rect },
    /// An existing pane's canvas.
    Pane { key: SceneKey, rect: egui::Rect },
    /// The edge band that creates a pane on release.
    SplitEdge { side: SplitSide, rect: egui::Rect },
}

impl LayerDropTarget {
    /// Rectangle the drop highlight is painted in.
    pub(crate) fn rect(self) -> egui::Rect {
        match self {
            Self::SceneTab { rect, .. }
            | Self::NewScene { rect }
            | Self::Pane { rect, .. }
            | Self::SplitEdge { rect, .. } => rect,
        }
    }
}

/// One user intent. The coordinator validates live keys and commits mutations.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WorkspaceCommand {
    /// Clear the graphics fault latch in every scene and retry drawing.
    RetryGraphics,
    /// Create `scene` in a new pane split beside `anchor`.
    CreateScene {
        anchor: SceneKey,
        scene: SceneKey,
        pane: PaneId,
        side: SplitSide,
    },
    /// Focus the pane holding `target`.
    Activate(PaneTarget),
    /// Switch the workspace layout.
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
    /// Undo the newest step on the scene's timeline.
    Undo {
        scene: SceneKey,
    },
    /// Redo the next step on the scene's timeline.
    Redo {
        scene: SceneKey,
    },
}
