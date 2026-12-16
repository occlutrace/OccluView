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
mod tests {
    use super::*;

    fn wheel(
        unit: egui::MouseWheelUnit,
        delta: egui::Vec2,
        modifiers: egui::Modifiers,
    ) -> egui::Event {
        egui::Event::MouseWheel {
            unit,
            delta,
            phase: egui::TouchPhase::Move,
            modifiers,
        }
    }

    #[test]
    fn wheel_delta_from_events_keeps_point_units() {
        let events = [wheel(
            egui::MouseWheelUnit::Point,
            egui::vec2(2.5, -7.0),
            egui::Modifiers::NONE,
        )];

        assert_eq!(
            wheel_delta_from_events(&events, 40.0, 600.0),
            egui::vec2(2.5, -7.0)
        );
    }

    #[test]
    fn point_scroll_delta_uses_only_pixel_events_and_respects_shift() {
        let events = [
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(4.0, -6.0),
                egui::Modifiers::NONE,
            ),
            wheel(
                egui::MouseWheelUnit::Line,
                egui::vec2(100.0, 200.0),
                egui::Modifiers::NONE,
            ),
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(2.0, 3.0),
                egui::Modifiers::SHIFT,
            ),
        ];

        assert_eq!(
            point_scroll_delta_from_events(&events),
            egui::vec2(9.0, -6.0)
        );
    }

    #[test]
    fn wheel_delta_from_events_scales_line_units() {
        let events = [wheel(
            egui::MouseWheelUnit::Line,
            egui::vec2(-2.0, 3.0),
            egui::Modifiers::NONE,
        )];

        assert_eq!(
            wheel_delta_from_events(&events, 40.0, 600.0),
            egui::vec2(-80.0, 120.0)
        );
    }

    #[test]
    fn wheel_delta_from_events_scales_page_units_by_viewport_height() {
        let events = [wheel(
            egui::MouseWheelUnit::Page,
            egui::vec2(0.5, -1.0),
            egui::Modifiers::NONE,
        )];

        assert_eq!(
            wheel_delta_from_events(&events, 40.0, 720.0),
            egui::vec2(360.0, -720.0)
        );
    }

    #[test]
    fn wheel_delta_from_events_uses_each_events_shift_modifier() {
        let shift = egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        let events = [
            wheel(egui::MouseWheelUnit::Point, egui::vec2(2.0, 3.0), shift),
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(7.0, 11.0),
                egui::Modifiers::NONE,
            ),
        ];

        assert_eq!(
            wheel_delta_from_events(&events, 40.0, 600.0),
            egui::vec2(12.0, 11.0)
        );
    }

    #[test]
    fn non_finite_wheel_events_do_not_poison_the_sum() {
        let events = [
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(f32::NAN, f32::INFINITY),
                egui::Modifiers::NONE,
            ),
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(3.0, 5.0),
                egui::Modifiers::NONE,
            ),
        ];
        assert_eq!(
            wheel_delta_from_events(&events, 40.0, 600.0),
            egui::vec2(3.0, 5.0)
        );
        assert_eq!(
            point_scroll_delta_from_events(&events),
            egui::vec2(3.0, 5.0)
        );

        let overflowing = [
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(f32::MAX, 0.0),
                egui::Modifiers::NONE,
            ),
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(f32::MAX, 0.0),
                egui::Modifiers::NONE,
            ),
        ];
        assert!(
            wheel_delta_from_events(&overflowing, 40.0, 600.0).is_finite(),
            "a summing overflow must not pass infinity to a camera"
        );
    }

    #[test]
    fn wheel_delta_from_events_sums_multiple_events_in_arrival_order() {
        let events = [
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(0.0, 1.0e20),
                egui::Modifiers::NONE,
            ),
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(0.0, -1.0e20),
                egui::Modifiers::NONE,
            ),
            wheel(
                egui::MouseWheelUnit::Point,
                egui::vec2(4.0, 3.0),
                egui::Modifiers::NONE,
            ),
        ];

        assert_eq!(
            wheel_delta_from_events(&events, 40.0, 600.0),
            egui::vec2(4.0, 3.0)
        );
    }

    #[test]
    fn wheel_delta_from_events_take_preserves_non_wheel_events() {
        let ctx = egui::Context::default();
        let pointer = egui::pos2(12.0, 18.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events: vec![
                egui::Event::PointerMoved(pointer),
                wheel(
                    egui::MouseWheelUnit::Point,
                    egui::vec2(0.0, 50.0),
                    egui::Modifiers::NONE,
                ),
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let mut taken = None;
        let mut remaining = Vec::new();
        let mut smooth = None;

        ctx.run_ui(input, |ui| {
            taken = Some(take_raw_wheel_delta(ui.ctx()));
            remaining = ui.ctx().input(|input| input.raw.events.clone());
            smooth = Some(ui.ctx().input(|input| input.smooth_scroll_delta));
        })
        .drop_without_applying_deltas();

        assert_eq!(taken, Some(egui::vec2(0.0, 50.0)));
        assert_eq!(remaining.len(), 2);
        assert!(matches!(remaining[0], egui::Event::PointerMoved(pos) if pos == pointer));
        assert!(matches!(
            remaining[1],
            egui::Event::Key {
                key: egui::Key::A,
                pressed: true,
                ..
            }
        ));
        assert_eq!(smooth, Some(egui::Vec2::ZERO));
    }

    #[test]
    fn wheel_delta_from_events_preserves_trackpad_phase_independence() {
        let events = [egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, 120.0),
            phase: egui::TouchPhase::End,
            modifiers: egui::Modifiers::NONE,
        }];

        assert_eq!(
            wheel_delta_from_events(&events, 40.0, 600.0),
            egui::vec2(0.0, 120.0),
            "the raw-wheel contract reads each native event regardless of trackpad phase"
        );
    }

    #[test]
    fn take_raw_point_wheel_delta_for_pan_consumes_point_events_only_when_panning() {
        let ctx = egui::Context::default();
        let pointer = egui::pos2(12.0, 18.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events: vec![
                egui::Event::PointerMoved(pointer),
                wheel(
                    egui::MouseWheelUnit::Point,
                    egui::vec2(0.0, 50.0),
                    egui::Modifiers::NONE,
                ),
            ],
            ..Default::default()
        };
        let mut ignored = None;
        let mut taken = None;
        let mut remaining = Vec::new();
        let mut smooth = None;

        ctx.run_ui(input, |ui| {
            ignored = Some(take_raw_point_wheel_delta_for_pan(
                ui.ctx(),
                ScrollBehavior::Zoom,
            ));
            taken = Some(take_raw_point_wheel_delta_for_pan(
                ui.ctx(),
                ScrollBehavior::Pan,
            ));
            remaining = ui.ctx().input(|input| input.raw.events.clone());
            smooth = Some(ui.ctx().input(|input| input.smooth_scroll_delta));
        })
        .drop_without_applying_deltas();

        assert_eq!(ignored, Some(egui::Vec2::ZERO));
        assert_eq!(taken, Some(egui::vec2(0.0, 50.0)));
        assert_eq!(remaining.len(), 1);
        assert!(matches!(remaining[0], egui::Event::PointerMoved(pos) if pos == pointer));
        assert_eq!(smooth, Some(egui::Vec2::ZERO));
    }

    #[test]
    fn take_raw_point_wheel_delta_drains_only_point_events() {
        let ctx = egui::Context::default();
        let pointer = egui::pos2(12.0, 18.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events: vec![
                egui::Event::PointerMoved(pointer),
                wheel(
                    egui::MouseWheelUnit::Point,
                    egui::vec2(2.5, -7.0),
                    egui::Modifiers::NONE,
                ),
                wheel(
                    egui::MouseWheelUnit::Line,
                    egui::vec2(0.0, 3.0),
                    egui::Modifiers::NONE,
                ),
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let mut taken = None;
        let mut remaining = Vec::new();
        let mut smooth = None;

        ctx.run_ui(input, |ui| {
            taken = Some(take_raw_point_wheel_delta(ui.ctx()));
            remaining = ui.ctx().input(|input| input.raw.events.clone());
            smooth = Some(ui.ctx().input(|input| input.smooth_scroll_delta));
        })
        .drop_without_applying_deltas();

        assert_eq!(taken, Some(egui::vec2(2.5, -7.0)));
        assert_eq!(remaining.len(), 3);
        assert!(matches!(remaining[0], egui::Event::PointerMoved(pos) if pos == pointer));
        assert!(matches!(
            remaining[1],
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                ..
            }
        ));
        assert!(matches!(
            remaining[2],
            egui::Event::Key {
                key: egui::Key::A,
                pressed: true,
                ..
            }
        ));
        assert_eq!(smooth, Some(egui::Vec2::ZERO));
    }
}
