//! Frame-to-event decision logic for the armed mesh-edit lasso.
//!
//! Capture starts on the primary press edge, not on egui's click, so a fast hand
//! still places a point. Freehand points are sampled while the button stays held.
//! No egui side effects: one frame of pointer and key facts in, one
//! [`LassoEvent`] out, so it is testable without a context.

use eframe::egui::Pos2;

/// A closed outline needs at least a triangle's worth of points.
pub(crate) const MIN_LASSO_POINTS: usize = 3;

/// Pressing this close (screen px) to the first point closes the outline.
pub(crate) const CLOSE_FIRST_RADIUS_PX: f32 = 8.0;

/// Minimum cursor travel before a freehand sample and for press dedup, in screen px.
pub(crate) const FREEHAND_MIN_SPACING_PX: f32 = 4.0;

/// One frame of pointer and key facts plus an outline summary. Screen points.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LassoFrameInput {
    pub pressed: bool,
    pub down: bool,
    pub double_clicked: bool,
    pub enter: bool,
    pub escape: bool,
    /// Pointer is over the viewport and not covered by an egui window or panel.
    pub over_viewport: bool,
    /// Press position on a press frame, else the cursor.
    pub pointer_pos: Option<Pos2>,
    /// First captured point, if any. Pressing near it closes the outline.
    pub first_point: Option<Pos2>,
    /// Last captured point, used for spacing and dedup.
    pub last_point: Option<Pos2>,
    pub point_count: usize,
}

/// Action the viewport adapter should take for the current frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LassoEvent {
    /// Append an explicit vertex, creating the outline if none exists.
    AddPoint(Pos2),
    /// Append a freehand sample from a drag.
    Sample(Pos2),
    Close,
    /// Abandon the outline; the lasso stays armed.
    Drop,
    None,
}

/// Decide what one frame of input means.
///
/// Precedence: Esc, then Enter or double-click, then primary press, then freehand.
pub(crate) fn decide(input: &LassoFrameInput) -> LassoEvent {
    let outline_active = input.point_count > 0;

    if input.escape {
        return if outline_active {
            LassoEvent::Drop
        } else {
            LassoEvent::None
        };
    }

    if input.enter || input.double_clicked {
        // Too few points refuses the close and keeps the drawn outline.
        if outline_active && input.point_count >= MIN_LASSO_POINTS {
            return LassoEvent::Close;
        }
        return LassoEvent::None;
    }

    if input.pressed {
        if !input.over_viewport {
            return LassoEvent::None;
        }
        let Some(pos) = input.pointer_pos else {
            return LassoEvent::None;
        };
        if outline_active
            && input.point_count >= MIN_LASSO_POINTS
            && input
                .first_point
                .is_some_and(|first| first.distance(pos) <= CLOSE_FIRST_RADIUS_PX)
        {
            return LassoEvent::Close;
        }
        if point_is_new(pos, input.last_point) {
            return LassoEvent::AddPoint(pos);
        }
        return LassoEvent::None;
    }

    // Freehand sampling while the button is held.
    if input.down && outline_active && input.over_viewport {
        if let Some(pos) = input.pointer_pos {
            if point_is_new(pos, input.last_point) {
                return LassoEvent::Sample(pos);
            }
        }
    }

    LassoEvent::None
}

/// True for the first point, or when at least the freehand spacing from `last`.
fn point_is_new(pos: Pos2, last: Option<Pos2>) -> bool {
    last.is_none_or(|last| last.distance(pos) >= FREEHAND_MIN_SPACING_PX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    /// A frame with no input and the given outline.
    fn frame(points: &[Pos2]) -> LassoFrameInput {
        LassoFrameInput {
            over_viewport: true,
            first_point: points.first().copied(),
            last_point: points.last().copied(),
            point_count: points.len(),
            ..LassoFrameInput::default()
        }
    }

    #[test]
    fn fast_press_still_places_a_point_when_egui_would_drop_the_click() {
        let input = LassoFrameInput {
            pressed: true,
            down: true,
            pointer_pos: Some(pos2(120.0, 80.0)),
            ..frame(&[])
        };
        assert_eq!(decide(&input), LassoEvent::AddPoint(pos2(120.0, 80.0)));
    }

    #[test]
    fn click_click_makes_straight_segments() {
        let input = LassoFrameInput {
            pressed: true,
            down: true,
            pointer_pos: Some(pos2(200.0, 200.0)),
            ..frame(&[pos2(100.0, 100.0)])
        };
        assert_eq!(decide(&input), LassoEvent::AddPoint(pos2(200.0, 200.0)));
    }

    #[test]
    fn freehand_drag_samples_when_moved_far_enough() {
        let input = LassoFrameInput {
            pressed: false,
            down: true,
            pointer_pos: Some(pos2(110.0, 100.0)),
            ..frame(&[pos2(100.0, 100.0)])
        };
        assert_eq!(decide(&input), LassoEvent::Sample(pos2(110.0, 100.0)));
    }

    #[test]
    fn freehand_drag_ignores_tiny_movement() {
        let input = LassoFrameInput {
            pressed: false,
            down: true,
            pointer_pos: Some(pos2(101.0, 100.0)),
            ..frame(&[pos2(100.0, 100.0)])
        };
        assert_eq!(decide(&input), LassoEvent::None);
    }

    #[test]
    fn coincident_press_is_deduped() {
        let input = LassoFrameInput {
            pressed: true,
            down: true,
            pointer_pos: Some(pos2(100.5, 100.0)),
            ..frame(&[pos2(0.0, 0.0), pos2(50.0, 0.0), pos2(100.0, 100.0)])
        };
        assert_eq!(decide(&input), LassoEvent::None);
    }

    #[test]
    fn press_on_first_point_closes_when_polygon_is_complete() {
        let points = [pos2(100.0, 100.0), pos2(200.0, 100.0), pos2(150.0, 200.0)];
        let input = LassoFrameInput {
            pressed: true,
            down: true,
            pointer_pos: Some(pos2(103.0, 101.0)),
            ..frame(&points)
        };
        assert_eq!(decide(&input), LassoEvent::Close);
    }

    #[test]
    fn press_near_first_point_adds_when_too_few_points() {
        let points = [pos2(100.0, 100.0), pos2(200.0, 100.0)];
        let input = LassoFrameInput {
            pressed: true,
            down: true,
            pointer_pos: Some(pos2(102.0, 100.0)),
            ..frame(&points)
        };
        assert_eq!(decide(&input), LassoEvent::AddPoint(pos2(102.0, 100.0)));
    }

    #[test]
    fn double_click_closes_when_polygon_is_complete() {
        let points = [pos2(0.0, 0.0), pos2(50.0, 0.0), pos2(25.0, 40.0)];
        let input = LassoFrameInput {
            double_clicked: true,
            ..frame(&points)
        };
        assert_eq!(decide(&input), LassoEvent::Close);
    }

    #[test]
    fn enter_closes_when_polygon_is_complete() {
        let points = [pos2(0.0, 0.0), pos2(50.0, 0.0), pos2(25.0, 40.0)];
        let input = LassoFrameInput {
            enter: true,
            ..frame(&points)
        };
        assert_eq!(decide(&input), LassoEvent::Close);
    }

    #[test]
    fn close_gesture_refused_under_three_points() {
        let points = [pos2(0.0, 0.0), pos2(50.0, 0.0)];
        let by_double = LassoFrameInput {
            double_clicked: true,
            ..frame(&points)
        };
        let by_enter = LassoFrameInput {
            enter: true,
            ..frame(&points)
        };
        assert_eq!(decide(&by_double), LassoEvent::None);
        assert_eq!(decide(&by_enter), LassoEvent::None);
    }

    #[test]
    fn escape_drops_an_active_outline_but_is_inert_when_empty() {
        let active = LassoFrameInput {
            escape: true,
            ..frame(&[pos2(0.0, 0.0), pos2(1.0, 1.0)])
        };
        assert_eq!(decide(&active), LassoEvent::Drop);

        let empty = LassoFrameInput {
            escape: true,
            ..frame(&[])
        };
        assert_eq!(decide(&empty), LassoEvent::None);
    }

    #[test]
    fn press_over_an_egui_window_is_ignored() {
        let input = LassoFrameInput {
            pressed: true,
            down: true,
            over_viewport: false,
            pointer_pos: Some(pos2(10.0, 10.0)),
            ..frame(&[pos2(0.0, 0.0)])
        };
        assert_eq!(decide(&input), LassoEvent::None);
    }

    #[test]
    fn escape_wins_over_a_simultaneous_press() {
        let input = LassoFrameInput {
            pressed: true,
            down: true,
            escape: true,
            pointer_pos: Some(pos2(10.0, 10.0)),
            ..frame(&[pos2(0.0, 0.0), pos2(5.0, 5.0)])
        };
        assert_eq!(decide(&input), LassoEvent::Drop);
    }
}
