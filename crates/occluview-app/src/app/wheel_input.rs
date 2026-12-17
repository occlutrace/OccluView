//! Wheel input for the viewport: `raw_*` reads the unsmoothed delta without
//! consuming events, `take_*` drains events and clears egui's smoothed delta.
//! A Shift wheel folds its vertical component into x.

use eframe::egui;

use crate::settings::ScrollBehavior;

fn shift_folded_delta(delta: egui::Vec2, modifiers: egui::Modifiers) -> egui::Vec2 {
    if modifiers.shift {
        egui::vec2(delta.x + delta.y, 0.0)
    } else {
        delta
    }
}

fn add_finite_wheel_delta(sum: egui::Vec2, delta: egui::Vec2) -> egui::Vec2 {
    if !delta.is_finite() {
        return sum;
    }
    let next = sum + delta;
    if next.is_finite() { next } else { sum }
}

/// Sum raw wheel events into a pixel delta: Point in pixels, Line by
/// `line_scroll_speed`, and Page by `page_height`. Shift folds y into x.
fn wheel_delta_from_events(
    events: &[egui::Event],
    line_scroll_speed: f32,
    page_height: f32,
) -> egui::Vec2 {
    events.iter().fold(egui::Vec2::ZERO, |sum, event| {
        let egui::Event::MouseWheel {
            unit,
            delta,
            modifiers,
            ..
        } = event
        else {
            return sum;
        };

        let mut delta = match unit {
            egui::MouseWheelUnit::Point => *delta,
            egui::MouseWheelUnit::Line => line_scroll_speed * *delta,
            egui::MouseWheelUnit::Page => page_height * *delta,
        };
        delta = shift_folded_delta(delta, *modifiers);
        add_finite_wheel_delta(sum, delta)
    })
}

fn point_scroll_delta_from_events(events: &[egui::Event]) -> egui::Vec2 {
    events.iter().fold(egui::Vec2::ZERO, |sum, event| {
        let egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            modifiers,
            ..
        } = event
        else {
            return sum;
        };
        let delta = shift_folded_delta(*delta, *modifiers);
        add_finite_wheel_delta(sum, delta)
    })
}

/// Consume only pixel-unit wheel events and clear the smoothed delta, leaving
/// line and page events for `raw_wheel_delta`.
fn take_raw_point_wheel_delta(ctx: &egui::Context) -> egui::Vec2 {
    ctx.input_mut(|input| {
        let has_point_events = input.raw.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    ..
                }
            )
        });
        if !has_point_events {
            return egui::Vec2::ZERO;
        }

        let delta = point_scroll_delta_from_events(&input.raw.events);
        input.raw.events.retain(|event| {
            !matches!(
                event,
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    ..
                }
            )
        });
        input.smooth_scroll_delta = egui::Vec2::ZERO;
        delta
    })
}

/// Consume pixel-unit scroll only when `behavior` pans the viewport; otherwise leave it
/// for `raw_wheel_delta`.
pub(super) fn take_raw_point_wheel_delta_for_pan(
    ctx: &egui::Context,
    behavior: ScrollBehavior,
) -> egui::Vec2 {
    if behavior == ScrollBehavior::Pan {
        take_raw_point_wheel_delta(ctx)
    } else {
        egui::Vec2::ZERO
    }
}

/// Read this pass's unsmoothed wheel events without consuming them.
pub(super) fn raw_wheel_delta(ctx: &egui::Context) -> egui::Vec2 {
    let line_scroll_speed = ctx.options(|options| options.input_options.line_scroll_speed);
    ctx.input(|input| {
        wheel_delta_from_events(
            &input.raw.events,
            line_scroll_speed,
            input.viewport_rect().height(),
        )
    })
}

/// Consume every wheel event, sum the pixel delta, and clear the smoothed
/// delta so egui does not apply the same scroll again.
pub(super) fn take_raw_wheel_delta(ctx: &egui::Context) -> egui::Vec2 {
    let line_scroll_speed = ctx.options(|options| options.input_options.line_scroll_speed);
    ctx.input_mut(|input| {
        let delta = wheel_delta_from_events(
            &input.raw.events,
            line_scroll_speed,
            input.viewport_rect().height(),
        );
        input
            .raw
            .events
            .retain(|event| !matches!(event, egui::Event::MouseWheel { .. }));
        input.smooth_scroll_delta = egui::Vec2::ZERO;
        delta
    })
}

#[cfg(test)]
mod tests;
