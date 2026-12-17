//! Frame-to-event decisions for the armed mesh-edit lasso. Capture starts on the
//! press edge, not egui's click; freehand points are sampled while held.

use eframe::egui::Pos2;

/// Minimum captured points before the outline can close.
pub const MIN_LASSO_POINTS: usize = 3;

/// Pointer input for one lasso frame. Screen points.
#[derive(Clone, Copy, Debug, Default)]
pub struct LassoPointerInput {
    /// Pointer press edge this frame.
    pub pressed: bool,
    /// Pointer held down this frame.
    pub down: bool,
    /// Pointer is over the viewport and not covered by an egui window or panel.
    pub over_viewport: bool,
}

/// Key input for one lasso frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct LassoKeyInput {
    /// Enter key pressed this frame.
    pub enter: bool,
    /// Escape key pressed this frame.
    pub escape: bool,
}

/// One frame of pointer and key input. Screen points.
#[derive(Clone, Copy, Debug, Default)]
pub struct LassoFrameInput {
    /// Pointer input for the frame.
    pub pointer: LassoPointerInput,
    /// Key input for the frame.
    pub keys: LassoKeyInput,
    /// Whether a double click completed this frame.
    pub double_clicked: bool,
    /// Press position on a press frame, else the cursor.
    pub pointer_pos: Option<Pos2>,
    /// First captured point, if any.
    pub first_point: Option<Pos2>,
    /// Most recently captured point, if any.
    pub last_point: Option<Pos2>,
    /// Number of points captured so far.
    pub point_count: usize,
}

/// One frame's decision for the lasso outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LassoEvent {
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
pub fn decide(input: &LassoFrameInput) -> LassoEvent {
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
            && input.first_point.is_some_and(|first| {
                first.distance(pos) <= crate::ui::theme::metrics::RADIUS_FLOATING_PX
            })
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
    last.is_none_or(|last| last.distance(pos) >= crate::ui::theme::metrics::SPACE_XS)
}

#[cfg(test)]
mod tests;
