//! Workspace commands and the drag data that produces them.

use eframe::egui;
use occluview_core::SceneMeshId;

use super::id::{PaneId, SceneKey};
use super::input::PaneTarget;
use super::layout::WorkspaceLayout;

/// Number of RGBA channels in a layer tint.
const LAYER_TINT_CHANNELS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum SplitSide {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum TransferDestination {
    Existing(SceneKey),
    CreateBeside {
        scene: SceneKey,
        pane: PaneId,
        side: SplitSide,
    },
}

/// Ordered layer IDs for one workspace transfer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) struct LayerIds(Vec<SceneMeshId>);

impl LayerIds {
    #[must_use]
    pub(in crate::app) fn one(id: SceneMeshId) -> Self {
        Self(vec![id])
    }

    #[cfg(test)]
    pub(in crate::app::workspace) fn many(ids: Vec<SceneMeshId>) -> Self {
        Self(ids)
    }

    #[must_use]
    pub(in crate::app) fn as_slice(&self) -> &[SceneMeshId] {
        &self.0
    }
}

/// Drag data; geometry stays with the source scene until commit.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) struct LayerDragPayload {
    pub(in crate::app) source: SceneKey,
    pub(in crate::app) layer: SceneMeshId,
    pub(in crate::app) label: String,
    pub(in crate::app) tint: [f32; LAYER_TINT_CHANNELS],
}

/// Where a live layer drag would land; `rect` is the area to highlight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app::workspace) enum LayerDropTarget {
    SceneTab { key: SceneKey, rect: egui::Rect },
    NewScene { rect: egui::Rect },
    Pane { key: SceneKey, rect: egui::Rect },
    SplitEdge { side: SplitSide, rect: egui::Rect },
}

impl LayerDropTarget {
    pub(in crate::app::workspace) fn rect(self) -> egui::Rect {
        match self {
            Self::SceneTab { rect, .. }
            | Self::NewScene { rect }
            | Self::Pane { rect, .. }
            | Self::SplitEdge { rect, .. } => rect,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) enum WorkspaceCommand {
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
