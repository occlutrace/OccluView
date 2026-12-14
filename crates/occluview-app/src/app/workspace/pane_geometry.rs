//! Pure pane rectangle arithmetic used by the workspace composition.

use eframe::egui::{pos2, Rect};

use super::state::SceneSession;
use crate::app::workspace::id::PaneId;
use crate::app::workspace::layout::{EffectiveLayout, WorkspaceLayout};

/// Header band height, in points.
pub(super) const PANE_HEADER_HEIGHT: f32 = 30.0;

/// Header band at the top of `rect`, capped at its height.
pub(super) fn pane_header_rect(rect: Rect) -> Rect {
    Rect::from_min_max(
        rect.min,
        pos2(
            rect.right(),
            (rect.top() + PANE_HEADER_HEIGHT).min(rect.bottom()),
        ),
    )
}

/// Whether `pane` owns a visible rectangle in this frame layout.
pub(super) fn pane_is_visible(layout: EffectiveLayout, pane: PaneId) -> bool {
    match layout {
        EffectiveLayout::Single { pane: visible, .. } => pane == visible,
        EffectiveLayout::SideBySide { left, right, .. } => pane == left.pane || pane == right.pane,
    }
}

/// Returns whether the layout changed.
pub(super) fn collapse_single_layout_to_active(
    layout: &mut WorkspaceLayout,
    active_pane: PaneId,
) -> bool {
    let WorkspaceLayout::Single { pane } = layout else {
        return false;
    };
    if *pane == active_pane {
        return false;
    }
    *layout = WorkspaceLayout::single(active_pane);
    true
}

/// Split showing the first two scenes, or single when fewer exist.
pub(super) fn default_split(scenes: &[SceneSession]) -> WorkspaceLayout {
    let Some(left) = scenes.first() else {
        return WorkspaceLayout::single(PaneId::INITIAL);
    };
    let Some(right) = scenes.get(1) else {
        return WorkspaceLayout::single(left.pane);
    };
    WorkspaceLayout::SideBySide {
        left: left.pane,
        right: right.pane,
        ratio: 0.5,
    }
}

/// Divider rectangle when this frame layout is split.
pub(super) fn divider_rect(layout: EffectiveLayout) -> Option<Rect> {
    match layout {
        EffectiveLayout::Single { .. } => None,
        EffectiveLayout::SideBySide { divider, .. } => Some(divider),
    }
}
