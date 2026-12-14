//! Pure pane rectangle arithmetic used by the workspace composition.

use eframe::egui::{pos2, Rect};

use crate::app::workspace::id::PaneId;
use crate::app::workspace::layout::EffectiveLayout;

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

/// Divider rectangle when this frame layout is split.
pub(super) fn divider_rect(layout: EffectiveLayout) -> Option<Rect> {
    match layout {
        EffectiveLayout::Single { .. } => None,
        EffectiveLayout::SideBySide { divider, .. } => Some(divider),
    }
}
