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
