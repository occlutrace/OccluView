//! Frame-to-event decisions for the armed mesh-edit lasso. Capture starts on the
//! press edge, not egui's click; freehand points are sampled while held.

use eframe::egui::Pos2;

/// Minimum captured points before the outline can close.
pub(crate) const MIN_LASSO_POINTS: usize = 3;

/// Close-press radius around the first point, in screen px.
const CLOSE_FIRST_RADIUS_PX: f32 = 8.0;

/// Minimum cursor travel between samples and presses, in screen px.
const FREEHAND_MIN_SPACING_PX: f32 = 4.0;

/// Pointer input for one lasso frame. Screen points.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LassoPointerInput {
    pub(crate) pressed: bool,
    pub(crate) down: bool,
    /// Pointer is over the viewport and not covered by an egui window or panel.
    pub(crate) over_viewport: bool,
}

/// Key input for one lasso frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LassoKeyInput {
    pub(crate) enter: bool,
    pub(crate) escape: bool,
}

/// One frame of pointer and key input. Screen points.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LassoFrameInput {
    pub(crate) pointer: LassoPointerInput,
    pub(crate) keys: LassoKeyInput,
    pub(crate) double_clicked: bool,
    /// Press position on a press frame, else the cursor.
    pub(crate) pointer_pos: Option<Pos2>,
    /// First captured point, if any.
    pub(crate) first_point: Option<Pos2>,
    pub(crate) last_point: Option<Pos2>,
    pub(crate) point_count: usize,
}

/// One frame's decision for the lasso outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LassoEvent {
    /// Append an explicit vertex, creating the outline if none exists.
    AddPoint(Pos2),
    /// Append a freehand sample from a drag.
    Sample(Pos2),
    /// Finish the outline with the captured points.
    Close,
    /// Discard the active outline.
    Drop,
    /// Leave the outline unchanged.
    None,
}

/// Decide what one frame of input means. Precedence: Esc, close, press, freehand.
pub(crate) fn decide(input: &LassoFrameInput) -> LassoEvent {
    let outline_active = input.point_count > 0;

    if input.keys.escape {
        return if outline_active {
            LassoEvent::Drop
        } else {
            LassoEvent::None
        };
    }

    if input.keys.enter || input.double_clicked {
        if outline_active && input.point_count >= MIN_LASSO_POINTS {
            return LassoEvent::Close;
        }
        return LassoEvent::None;
    }

    if input.pointer.pressed {
        if !input.pointer.over_viewport {
            return LassoEvent::None;
        }
        let Some(pos) = input.pointer_pos else {
            return LassoEvent::None;
        };
        if !pos.is_finite() {
            return LassoEvent::None;
        }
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

    if input.pointer.down
        && outline_active
        && input.pointer.over_viewport
        && let Some(pos) = input.pointer_pos
    {
        if !pos.is_finite() {
            return LassoEvent::None;
        }
        if point_is_new(pos, input.last_point) {
            return LassoEvent::Sample(pos);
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

    fn pointer(pressed: bool, down: bool) -> LassoPointerInput {
        LassoPointerInput {
            pressed,
            down,
            over_viewport: true,
        }
    }

    fn keys(enter: bool, escape: bool) -> LassoKeyInput {
        LassoKeyInput { enter, escape }
    }

    fn frame(points: &[Pos2]) -> LassoFrameInput {
        LassoFrameInput {
            pointer: LassoPointerInput {
                over_viewport: true,
                ..Default::default()
            },
            keys: LassoKeyInput::default(),
            double_clicked: false,
            first_point: points.first().copied(),
            last_point: points.last().copied(),
            point_count: points.len(),
            ..Default::default()
        }
    }

    #[test]
    fn fast_press_still_places_a_point_when_egui_would_drop_the_click() {
        let input = LassoFrameInput {
            pointer: pointer(true, true),
            pointer_pos: Some(pos2(120.0, 80.0)),
            ..frame(&[])
        };
        assert_eq!(decide(&input), LassoEvent::AddPoint(pos2(120.0, 80.0)));
    }

    #[test]
    fn click_click_makes_straight_segments() {
        let input = LassoFrameInput {
            pointer: pointer(true, true),
            pointer_pos: Some(pos2(200.0, 200.0)),
            ..frame(&[pos2(100.0, 100.0)])
        };
        assert_eq!(decide(&input), LassoEvent::AddPoint(pos2(200.0, 200.0)));
    }

    #[test]
    fn freehand_drag_samples_when_moved_far_enough() {
        let input = LassoFrameInput {
            pointer: pointer(false, true),
            pointer_pos: Some(pos2(110.0, 100.0)),
            ..frame(&[pos2(100.0, 100.0)])
        };
        assert_eq!(decide(&input), LassoEvent::Sample(pos2(110.0, 100.0)));
    }

    #[test]
    fn freehand_drag_ignores_tiny_movement() {
        let input = LassoFrameInput {
            pointer: pointer(false, true),
            pointer_pos: Some(pos2(101.0, 100.0)),
            ..frame(&[pos2(100.0, 100.0)])
        };
        assert_eq!(decide(&input), LassoEvent::None);
    }

    #[test]
    fn freehand_drag_without_an_outline_is_ignored() {
        let input = LassoFrameInput {
            pointer: pointer(false, true),
            pointer_pos: Some(pos2(10.0, 10.0)),
            ..frame(&[])
        };
        assert_eq!(decide(&input), LassoEvent::None);
    }

    #[test]
    fn coincident_press_is_deduped() {
        let input = LassoFrameInput {
            pointer: pointer(true, true),
            pointer_pos: Some(pos2(100.5, 100.0)),
            ..frame(&[pos2(0.0, 0.0), pos2(50.0, 0.0), pos2(100.0, 100.0)])
        };
        assert_eq!(decide(&input), LassoEvent::None);
    }

    #[test]
    fn press_on_first_point_closes_when_polygon_is_complete() {
        let points = [pos2(100.0, 100.0), pos2(200.0, 100.0), pos2(150.0, 200.0)];
        let input = LassoFrameInput {
            pointer: pointer(true, true),
            pointer_pos: Some(pos2(103.0, 101.0)),
            ..frame(&points)
        };
        assert_eq!(decide(&input), LassoEvent::Close);
    }

    #[test]
    fn press_near_first_point_adds_when_too_few_points() {
        let points = [pos2(100.0, 100.0), pos2(200.0, 100.0)];
        let input = LassoFrameInput {
            pointer: pointer(true, true),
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
            keys: keys(true, false),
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
            keys: keys(true, false),
            ..frame(&points)
        };
        assert_eq!(decide(&by_double), LassoEvent::None);
        assert_eq!(decide(&by_enter), LassoEvent::None);
    }

    #[test]
    fn escape_drops_an_active_outline_but_is_inert_when_empty() {
        let active = LassoFrameInput {
            keys: keys(false, true),
            ..frame(&[pos2(0.0, 0.0), pos2(1.0, 1.0)])
        };
        assert_eq!(decide(&active), LassoEvent::Drop);

        let empty = LassoFrameInput {
            keys: keys(false, true),
            ..frame(&[])
        };
        assert_eq!(decide(&empty), LassoEvent::None);
    }

    #[test]
    fn press_over_an_egui_window_is_ignored() {
        let input = LassoFrameInput {
            pointer: LassoPointerInput {
                pressed: true,
                down: true,
                over_viewport: false,
            },
            pointer_pos: Some(pos2(10.0, 10.0)),
            ..frame(&[pos2(0.0, 0.0)])
        };
        assert_eq!(decide(&input), LassoEvent::None);
    }

    #[test]
    fn escape_wins_over_a_simultaneous_press() {
        let input = LassoFrameInput {
            pointer: pointer(true, true),
            keys: keys(false, true),
            pointer_pos: Some(pos2(10.0, 10.0)),
            ..frame(&[pos2(0.0, 0.0), pos2(5.0, 5.0)])
        };
        assert_eq!(decide(&input), LassoEvent::Drop);
    }

    #[test]
    fn close_radius_and_freehand_spacing_include_their_boundaries() {
        let points = [pos2(100.0, 100.0), pos2(200.0, 100.0), pos2(150.0, 200.0)];
        let at_close_radius = LassoFrameInput {
            pointer: pointer(true, false),
            pointer_pos: Some(pos2(108.0, 100.0)),
            ..frame(&points)
        };
        assert_eq!(decide(&at_close_radius), LassoEvent::Close);

        let outside_close_radius = LassoFrameInput {
            pointer: pointer(true, false),
            pointer_pos: Some(pos2(108.1, 100.0)),
            ..frame(&points)
        };
        assert_eq!(
            decide(&outside_close_radius),
            LassoEvent::AddPoint(pos2(108.1, 100.0))
        );

        let at_freehand_spacing = LassoFrameInput {
            pointer: pointer(false, true),
            pointer_pos: Some(pos2(104.0, 100.0)),
            ..frame(&[pos2(100.0, 100.0)])
        };
        assert_eq!(
            decide(&at_freehand_spacing),
            LassoEvent::Sample(pos2(104.0, 100.0))
        );

        let inside_freehand_spacing = LassoFrameInput {
            pointer: pointer(false, true),
            pointer_pos: Some(pos2(103.0, 100.0)),
            ..frame(&[pos2(100.0, 100.0)])
        };
        assert_eq!(decide(&inside_freehand_spacing), LassoEvent::None);
    }

    #[test]
    fn non_finite_pointer_positions_are_ignored() {
        let pressed = LassoFrameInput {
            pointer: pointer(true, true),
            pointer_pos: Some(pos2(f32::NAN, 10.0)),
            ..frame(&[])
        };
        assert_eq!(decide(&pressed), LassoEvent::None);
        let dragged = LassoFrameInput {
            pointer: pointer(false, true),
            pointer_pos: Some(pos2(10.0, f32::INFINITY)),
            ..frame(&[pos2(0.0, 0.0)])
        };
        assert_eq!(decide(&dragged), LassoEvent::None);
    }
}
