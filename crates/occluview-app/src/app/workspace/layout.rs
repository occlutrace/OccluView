//! Pure geometry for one or two side-by-side scene panes.

use eframe::egui::{Rect, pos2, vec2};

use super::commands::SplitSide;
use super::id::PaneId;

/// Smallest share of the content width the left pane may take.
pub(super) const MIN_RATIO: f32 = 0.05;

/// Largest share of the content width the left pane may take.
pub(super) const MAX_RATIO: f32 = 0.95;

/// Ratio used for new splits, divider reset, and non-finite input.
pub(super) const DEFAULT_RATIO: f32 = 0.5;

/// Width fraction from each outer edge that creates a new scene on release.
const EDGE_DROP_ZONE_FRACTION: f32 = 0.4;

/// Band along one outer edge that creates a scene on release.
pub(super) fn edge_drop_band(workspace_rect: Rect, side: SplitSide) -> Rect {
    let width = workspace_rect.width() * EDGE_DROP_ZONE_FRACTION;
    match side {
        SplitSide::Left => Rect::from_min_max(
            workspace_rect.min,
            pos2(workspace_rect.left() + width, workspace_rect.bottom()),
        ),
        SplitSide::Right => Rect::from_min_max(
            pos2(workspace_rect.right() - width, workspace_rect.top()),
            workspace_rect.max,
        ),
    }
}

/// Requested pane arrangement: one pane, or two panes at a stored width ratio.
/// `effective_rects` may show a single pane while the frame is too narrow for both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum WorkspaceLayout {
    Single {
        pane: PaneId,
    },
    SideBySide {
        left: PaneId,
        right: PaneId,
        ratio: f32,
    },
}

impl WorkspaceLayout {
    /// Single-pane layout showing `pane`.
    #[must_use]
    pub(in crate::app) const fn single(pane: PaneId) -> Self {
        Self::Single { pane }
    }

    /// Split two distinct panes at `ratio` of the content width; `ratio` is clamped to
    /// `MIN_RATIO..=MAX_RATIO`, and a non-finite value becomes `DEFAULT_RATIO`.
    pub(in crate::app) fn side_by_side(
        left: PaneId,
        right: PaneId,
        ratio: f32,
    ) -> Result<Self, LayoutError> {
        if left == right {
            return Err(LayoutError::DuplicatePane);
        }
        Ok(Self::SideBySide {
            left,
            right,
            ratio: normalized_ratio(ratio),
        })
    }

    /// Set a split ratio, normalized like `side_by_side`; a single layout is unchanged.
    #[must_use]
    pub(in crate::app) fn with_ratio(self, ratio: f32) -> Self {
        match self {
            Self::Single { pane } => Self::Single { pane },
            Self::SideBySide { left, right, .. } => Self::SideBySide {
                left,
                right,
                ratio: normalized_ratio(ratio),
            },
        }
    }

    /// Replace a single layout with `active_pane`; returns whether the layout changed.
    pub(super) fn retarget_single_pane(&mut self, active_pane: PaneId) -> bool {
        let Self::Single { pane } = self else {
            return false;
        };
        if *pane == active_pane {
            return false;
        }
        *self = Self::single(active_pane);
        true
    }

    /// Pane rectangles for this frame; a narrow frame falls back to the active pane
    /// without changing `self`.
    #[must_use]
    pub(super) fn effective_rects(
        self,
        available: Rect,
        active_pane: PaneId,
        constraints: LayoutConstraints,
    ) -> EffectiveLayout {
        let available = finite_rect(available);
        match self {
            Self::Single { pane } => EffectiveLayout::Single {
                pane,
                rect: available,
                reason: SingleViewReason::Requested,
            },
            Self::SideBySide { left, right, ratio } => {
                let divider_width = finite_nonnegative(constraints.divider_width);
                let minimum = finite_nonnegative(constraints.minimum_pane_width);
                let width = available.width();
                let content_width = width - divider_width;
                if content_width < minimum * 2.0 {
                    let pane = if active_pane == right { right } else { left };
                    return EffectiveLayout::Single {
                        pane,
                        rect: available,
                        reason: SingleViewReason::InsufficientWidth,
                    };
                }
                let content_width = content_width.max(0.0);

                let left_width = (content_width * normalized_ratio(ratio))
                    .clamp(minimum, content_width - minimum);
                let divider_min = pos2(available.left() + left_width, available.top());
                let divider_max = pos2(divider_min.x + divider_width, available.bottom());
                let right_min = pos2(divider_max.x, available.top());
                EffectiveLayout::SideBySide {
                    left: PaneRect {
                        pane: left,
                        rect: Rect::from_min_max(
                            available.min,
                            pos2(divider_min.x, available.bottom()),
                        ),
                    },
                    divider: Rect::from_min_max(divider_min, divider_max),
                    right: PaneRect {
                        pane: right,
                        rect: Rect::from_min_max(right_min, available.max),
                    },
                }
            }
        }
    }
}

/// Divider width and minimum pane width, in points, for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LayoutConstraints {
    pub(super) divider_width: f32,
    pub(super) minimum_pane_width: f32,
}

/// Pane identity paired with its frame rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PaneRect {
    pub(super) pane: PaneId,
    pub(super) rect: Rect,
}

/// Frame geometry, which falls back to one pane when the width is too small.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum EffectiveLayout {
    Single {
        pane: PaneId,
        rect: Rect,
        reason: SingleViewReason,
    },
    SideBySide {
        left: PaneRect,
        divider: Rect,
        right: PaneRect,
    },
}

/// Why the frame shows one pane instead of the requested split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SingleViewReason {
    Requested,
    InsufficientWidth,
}

/// Why a pane layout request was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum LayoutError {
    /// Both panes resolve to the same pane identity.
    DuplicatePane,
}

fn normalized_ratio(ratio: f32) -> f32 {
    if ratio.is_finite() {
        ratio.clamp(MIN_RATIO, MAX_RATIO)
    } else {
        DEFAULT_RATIO
    }
}

fn finite_nonnegative(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

fn finite_rect(rect: Rect) -> Rect {
    let min_x = if rect.min.x.is_finite() {
        rect.min.x
    } else {
        0.0
    };
    let min_y = if rect.min.y.is_finite() {
        rect.min.y
    } else {
        0.0
    };
    let width = finite_nonnegative(rect.width());
    let height = finite_nonnegative(rect.height());
    Rect::from_min_size(pos2(min_x, min_y), vec2(width, height))
}

#[cfg(test)]
mod tests;
