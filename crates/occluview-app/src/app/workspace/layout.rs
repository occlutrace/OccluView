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
mod tests {
    #![allow(
        clippy::float_cmp,
        reason = "Layout geometry tests compare exact expected coordinates and ratios."
    )]
    #![allow(
        clippy::expect_used,
        clippy::panic,
        clippy::unwrap_used,
        reason = "Layout tests assert fixture setup with expect, panic and unwrap."
    )]

    use eframe::egui::{Rect, pos2, vec2};

    use super::{
        EffectiveLayout, LayoutConstraints, LayoutError, SingleViewReason, WorkspaceLayout,
        edge_drop_band,
    };
    use crate::app::workspace::commands::SplitSide;
    use crate::app::workspace::id::PaneId;

    fn pane(id: u64) -> PaneId {
        PaneId::from_raw_for_test(id).unwrap()
    }

    #[test]
    fn split_respects_ratio_and_keeps_pane_order() {
        let layout = WorkspaceLayout::side_by_side(pane(10), pane(20), 0.25).unwrap();
        let frame = layout.effective_rects(
            Rect::from_min_max(pos2(10.0, 20.0), pos2(1010.0, 620.0)),
            pane(10),
            LayoutConstraints {
                divider_width: 8.0,
                minimum_pane_width: 100.0,
            },
        );

        let EffectiveLayout::SideBySide {
            left,
            divider,
            right,
        } = frame
        else {
            panic!("wide split should remain side by side");
        };
        assert_eq!(left.pane, pane(10));
        assert_eq!(right.pane, pane(20));
        assert_eq!(left.rect.left(), 10.0);
        assert_eq!(divider.left(), left.rect.right());
        assert_eq!(right.rect.right(), 1010.0);
        assert!((left.rect.width() / (left.rect.width() + right.rect.width()) - 0.25).abs() < 0.01);
    }

    #[test]
    fn narrow_frame_shows_active_pane_without_changing_requested_ratio() {
        let layout = WorkspaceLayout::side_by_side(pane(1), pane(2), 0.7).unwrap();
        let frame = layout.effective_rects(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(500.0, 400.0)),
            pane(2),
            LayoutConstraints {
                divider_width: 8.0,
                minimum_pane_width: 300.0,
            },
        );

        assert!(matches!(
            frame,
            EffectiveLayout::Single {
                pane: actual,
                reason: SingleViewReason::InsufficientWidth,
                ..
            } if actual == pane(2)
        ));
        assert!(matches!(layout, WorkspaceLayout::SideBySide { ratio, .. } if ratio == 0.7));
    }

    #[test]
    fn invalid_ratio_is_safe_and_duplicate_panes_are_rejected() {
        assert_eq!(
            WorkspaceLayout::side_by_side(pane(1), pane(1), 0.5),
            Err(LayoutError::DuplicatePane)
        );
        assert!(matches!(
            WorkspaceLayout::side_by_side(pane(1), pane(2), f32::NAN).unwrap(),
            WorkspaceLayout::SideBySide { ratio: 0.5, .. }
        ));
    }

    #[test]
    fn finite_ratios_are_clamped_to_the_visible_band() {
        assert!(matches!(
            WorkspaceLayout::side_by_side(pane(1), pane(2), -1.0).unwrap(),
            WorkspaceLayout::SideBySide { ratio: 0.05, .. }
        ));
        assert!(matches!(
            WorkspaceLayout::side_by_side(pane(1), pane(2), 2.0).unwrap(),
            WorkspaceLayout::SideBySide { ratio: 0.95, .. }
        ));
        let layout = WorkspaceLayout::side_by_side(pane(1), pane(2), 0.5).unwrap();
        assert_eq!(
            layout.with_ratio(f32::INFINITY),
            WorkspaceLayout::SideBySide {
                left: pane(1),
                right: pane(2),
                ratio: 0.5,
            }
        );
    }

    #[test]
    fn with_ratio_leaves_a_single_layout_unchanged() {
        let single = WorkspaceLayout::single(pane(1));
        assert_eq!(single.with_ratio(0.8), single);
        assert_eq!(single.with_ratio(f32::NAN), single);
    }

    #[test]
    fn split_requires_two_minimum_panes_and_the_divider() {
        let layout = WorkspaceLayout::side_by_side(pane(1), pane(2), 0.5).unwrap();
        let constraints = |minimum_pane_width| LayoutConstraints {
            divider_width: 8.0,
            minimum_pane_width,
        };
        let frame = |width: f32| {
            layout.effective_rects(
                Rect::from_min_max(pos2(0.0, 0.0), pos2(width, 400.0)),
                pane(1),
                constraints(300.0),
            )
        };

        assert!(
            matches!(frame(608.0), EffectiveLayout::SideBySide { .. }),
            "two 300-point panes plus the 8-point divider still split"
        );
        assert!(
            matches!(
                frame(607.0),
                EffectiveLayout::Single {
                    reason: SingleViewReason::InsufficientWidth,
                    ..
                }
            ),
            "one point less falls back to the active pane"
        );
    }

    #[test]
    fn the_create_bands_cover_the_outer_two_fifths_and_leave_the_middle() {
        let workspace = Rect::from_min_size(pos2(0.0, 100.0), vec2(1000.0, 600.0));
        let left = edge_drop_band(workspace, SplitSide::Left);
        let right = edge_drop_band(workspace, SplitSide::Right);

        assert!(left.contains(pos2(399.0, 400.0)), "inside the left band");
        assert!(!left.contains(pos2(401.0, 400.0)), "past the left band");
        assert!(right.contains(pos2(601.0, 400.0)), "inside the right band");
        assert!(!right.contains(pos2(599.0, 400.0)), "past the right band");
        assert!(
            left.right() < right.left(),
            "the middle must stay a cancellation"
        );
        assert!(
            left.width() >= workspace.width() * 0.35,
            "the create target must be far wider than a sliver: {left:?}"
        );
    }

    #[test]
    fn non_finite_and_negative_frame_inputs_are_sanitized_before_layout() {
        let layout = WorkspaceLayout::side_by_side(pane(1), pane(2), 0.5).unwrap();
        let frame = layout.effective_rects(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(f32::NAN, 400.0)),
            pane(1),
            LayoutConstraints {
                divider_width: f32::NAN,
                minimum_pane_width: -320.0,
            },
        );
        let EffectiveLayout::SideBySide {
            left,
            divider,
            right,
        } = frame
        else {
            panic!("zero width after sanitation still yields the requested split");
        };
        for rect in [left.rect, divider, right.rect] {
            assert!(
                rect.left().is_finite() && rect.right().is_finite(),
                "{rect:?}"
            );
            assert!(rect.width() >= 0.0 && rect.height() >= 0.0, "{rect:?}");
        }
        assert_eq!(left.rect.left(), 0.0, "a NaN origin becomes zero");
        assert_eq!(left.rect.width(), 0.0, "a NaN width becomes zero");
    }

    #[test]
    fn huge_finite_constraints_fall_back_instead_of_panicking() {
        let layout = WorkspaceLayout::side_by_side(pane(1), pane(2), 0.5).unwrap();
        let frame = layout.effective_rects(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0e20, 400.0)),
            pane(1),
            LayoutConstraints {
                divider_width: 1.0e20,
                minimum_pane_width: 320.0,
            },
        );
        assert!(matches!(
            frame,
            EffectiveLayout::Single {
                pane: actual,
                reason: SingleViewReason::InsufficientWidth,
                ..
            } if actual == pane(1)
        ));

        let frame = layout.effective_rects(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(500.0, 400.0)),
            pane(2),
            LayoutConstraints {
                divider_width: 1000.0,
                minimum_pane_width: 0.0,
            },
        );
        assert!(matches!(
            frame,
            EffectiveLayout::Single {
                pane: actual,
                reason: SingleViewReason::InsufficientWidth,
                ..
            } if actual == pane(2)
        ));
    }
}
