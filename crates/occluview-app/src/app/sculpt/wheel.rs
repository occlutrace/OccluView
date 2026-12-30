//! Sculpt wheel input: accumulated modified-wheel notches and brush setting changes.

use eframe::egui;

use crate::app::workspace::id::SceneKey;
use crate::mesh_editor::overlay;
use crate::sculpt::tool::SculptToolKind;

/// Points per wheel notch for sculpt radius and strength steps; a domain value, not layout.
const WHEEL_NOTCH_POINTS: f32 = 40.0_f32;

const WHEEL_GESTURE_GAP_SEC: f64 = 0.3;

/// Negative scroll direction step.
const WHEEL_NEGATIVE_STEP: f32 = -1.0;

fn wheel_direction(sign: f32) -> f32 {
    if sign > 0.0 { 1.0 } else { WHEEL_NEGATIVE_STEP }
}

/// Own a modified wheel without stepping the brush; its travel is dropped.
pub(super) fn claim_modified_sculpt_wheel(ctx: &egui::Context, scene_key: SceneKey) -> bool {
    let consumed = collect_sculpt_wheel_notches(ctx, scene_key).0;
    if consumed {
        ctx.data_mut(|data| {
            let accumulator =
                data.get_temp_mut_or_default::<SculptWheelAccumulator>(accumulator_id(scene_key));
            accumulator.travel = 0.0;
            accumulator.last_at = None;
        });
    }
    consumed
}

fn accumulator_id(scene_key: SceneKey) -> egui::Id {
    egui::Id::new(("occluview_sculpt_wheel_accumulator", scene_key))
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
        // Ctrl or Command changes strength; Shift changes radius. Ctrl wins when both are held.
        if ctrl {
            let kind = kind.unwrap_or(SculptToolKind::AddRemove);
            let next =
                kind.step_strength(overlay::sculpt_strength(ctx, scene_key, kind), direction);
            overlay::set_sculpt_strength(ctx, scene_key, kind, next);
        } else {
            let tip = overlay::sculpt_tip(ctx, scene_key);
            let next =
                tip.step_radius_mm(overlay::sculpt_radius_mm(ctx, scene_key, tip), direction);
            overlay::set_sculpt_radius_mm(ctx, scene_key, tip, next);
        }
    }
    true
}

fn collect_sculpt_wheel_notches(
    ctx: &egui::Context,
    scene_key: SceneKey,
) -> (bool, Vec<WheelNotch>) {
    let frame = ctx.cumulative_frame_nr();
    let (events, now) = ctx.input(|input| (input.raw.events.clone(), input.time));
    ctx.data_mut(|data| {
        let id = accumulator_id(scene_key);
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
            let direction = match unit {
                egui::MouseWheelUnit::Point => {
                    if scroll.abs() >= WHEEL_NOTCH_POINTS {
                        accumulator.travel = 0.0;
                        accumulator.last_at = None;
                        Some(wheel_direction(scroll))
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
                            Some(wheel_direction(travel_direction))
                        }
                    }
                }
                egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => {
                    accumulator.travel = 0.0;
                    accumulator.last_at = None;
                    Some(wheel_direction(scroll))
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
