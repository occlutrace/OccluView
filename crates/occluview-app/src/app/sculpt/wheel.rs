use eframe::egui;

use crate::app::workspace::id::SceneKey;
use crate::mesh_editor::overlay;
use crate::sculpt::tool::SculptToolKind;

/// Wheel travel that resolves to one notch, in egui points.
const WHEEL_NOTCH_POINTS: f32 = 40.0;
/// Idle time that discards partial wheel travel, in seconds.
const WHEEL_GESTURE_GAP_SEC: f64 = 0.3;

/// Claim the frame's modified wheel input for the sculpt tool; `true` when any is
/// present. The notches are dropped, and a later pass in the frame reports the claim
/// without applying them.
pub(super) fn has_modified_sculpt_wheel(ctx: &egui::Context, scene_key: SceneKey) -> bool {
    collect_sculpt_wheel_notches(ctx, scene_key).0
}

#[derive(Clone, Copy, Default)]
struct SculptWheelAccumulator {
    travel: f32,
    last_at: Option<f64>,
    processed_frame: Option<u64>,
    frame_owned: bool,
}

struct WheelNotch {
    ctrl: bool,
    direction: f32,
}

/// Apply the frame's modified wheel notches to the brush settings; `true` when the
/// frame's modified wheel input is claimed, also when an earlier pass claimed it, and
/// when the travel stayed below one notch.
pub(super) fn apply_sculpt_wheel_settings(
    ctx: &egui::Context,
    scene_key: SceneKey,
    kind: Option<SculptToolKind>,
) -> bool {
    let (consumed, notches) = collect_sculpt_wheel_notches(ctx, scene_key);
    if !consumed {
        return false;
    }
    for WheelNotch { ctrl, direction } in notches {
        // Ctrl changes strength; Shift changes size. Ctrl takes priority.
        if ctrl {
            let kind = kind.unwrap_or(SculptToolKind::AddRemove);
            let next = kind.step_strength(
                overlay::sculpt_strength(ctx, scene_key, kind),
                direction,
            );
            overlay::set_sculpt_strength(ctx, scene_key, kind, next);
        } else {
            let tip = overlay::sculpt_tip(ctx, scene_key);
            let next = tip.step_radius_mm(
                overlay::sculpt_radius_mm(ctx, scene_key, tip),
                direction,
            );
            overlay::set_sculpt_radius_mm(ctx, scene_key, tip, next);
        }
    }
    true
}

/// Claim and translate modified wheel input once per egui frame. A repeated pass in
/// the same frame reports the earlier claim and yields no notches.
#[allow(
    clippy::float_cmp,
    reason = "Wheel zero is a protocol sentinel; any nonzero sub-notch travel accumulates."
)]
fn collect_sculpt_wheel_notches(
    ctx: &egui::Context,
    scene_key: SceneKey,
) -> (bool, Vec<WheelNotch>) {
    let frame = ctx.cumulative_frame_nr();
    let (events, now) = ctx.input(|input| (input.raw.events.clone(), input.time));
    ctx.data_mut(|data| {
        let id = egui::Id::new(("occluview_sculpt_wheel_accumulator", scene_key));
        let mut accumulator = data
            .get_temp::<SculptWheelAccumulator>(id)
            .unwrap_or_default();
        if accumulator.processed_frame == Some(frame) {
            return (accumulator.frame_owned, Vec::new());
        }

        accumulator.processed_frame = Some(frame);
        let mut consumed = false;
        let mut notches = Vec::new();
        for event in events {
            let egui::Event::MouseWheel {
                unit,
                delta,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            let ctrl = modifiers.ctrl || modifiers.command;
            let shift = modifiers.shift;
            if !ctrl && !shift {
                continue;
            }
            consumed = true;
            let scroll = if delta.y == 0.0 { delta.x } else { delta.y };
            if !scroll.is_finite() || scroll == 0.0 {
                continue;
            }
            // Positive delta increases the brush parameter; egui-winit keeps native scroll signs.
            let direction = match unit {
                egui::MouseWheelUnit::Point => {
                    if scroll.abs() >= WHEEL_NOTCH_POINTS {
                        accumulator.travel = 0.0;
                        accumulator.last_at = None;
                        Some(if scroll > 0.0 { 1.0 } else { -1.0 })
                    } else {
                        if accumulator
                            .last_at
                            .is_none_or(|last| now - last > WHEEL_GESTURE_GAP_SEC)
                            || accumulator.travel * scroll < 0.0
                        {
                            accumulator.travel = 0.0;
                        }
                        accumulator.last_at = Some(now);
                        accumulator.travel += scroll;
                        if accumulator.travel.abs() < WHEEL_NOTCH_POINTS {
                            None
                        } else {
                            let travel_direction = accumulator.travel.signum();
                            accumulator.travel -= travel_direction * WHEEL_NOTCH_POINTS;
                            Some(if travel_direction > 0.0 { 1.0 } else { -1.0 })
                        }
                    }
                }
                egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => {
                    accumulator.travel = 0.0;
                    accumulator.last_at = None;
                    Some(if scroll > 0.0 { 1.0 } else { -1.0 })
                }
            };
            if let Some(direction) = direction {
                notches.push(WheelNotch { ctrl, direction });
            }
        }
        accumulator.frame_owned = consumed;
        data.insert_temp(id, accumulator);
        (consumed, notches)
    })
}
