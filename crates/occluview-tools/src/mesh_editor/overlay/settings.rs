//! Live mesh-editor settings in egui temporary data, keyed by [`SceneKey`].

use eframe::egui;

use crate::ids::SceneKey;
use crate::sculpt::tool::{SculptTip, SculptToolKind};

/// Default close-holes size limit in millimeters.
pub(super) const CLOSE_HOLES_LIMIT_DEFAULT_MM: f32 = 15.0;

/// Minimum close-holes size limit in millimeters.
pub(super) const CLOSE_HOLES_LIMIT_MIN_MM: f32 = 1.0;

/// Maximum close-holes size limit in millimeters.
pub(super) const CLOSE_HOLES_LIMIT_MAX_MM: f32 = 100.0;

/// Fixed-point scale used to round catalog values to six decimals.
const CATALOG_DECIMAL_SCALE: f64 = 1_000_000.0;

pub(super) fn scoped_id(label: &'static str, scene_key: SceneKey) -> egui::Id {
    egui::Id::new((label, scene_key))
}

fn close_holes_limit_value_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_close_holes_limit_mm", scene_key)
}

fn close_holes_limit_enabled_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_close_holes_limit_enabled", scene_key)
}

/// Close Holes rim limit in millimeters when enabled, or `None` when disabled.
pub fn close_holes_limit_mm(ctx: &egui::Context, scene_key: SceneKey) -> Option<f32> {
    close_holes_limit_enabled(ctx, scene_key).then(|| close_holes_limit_value_mm(ctx, scene_key))
}

/// Close Holes rim-perimeter limit in millimeters, or the default; ignores the enabled flag.
pub(super) fn close_holes_limit_value_mm(ctx: &egui::Context, scene_key: SceneKey) -> f32 {
    ctx.data(|data| data.get_temp::<f32>(close_holes_limit_value_id(scene_key)))
        .map_or(CLOSE_HOLES_LIMIT_DEFAULT_MM, clamp_close_holes_limit_mm)
}

pub(super) fn set_close_holes_limit_mm(ctx: &egui::Context, scene_key: SceneKey, limit_mm: f32) {
    ctx.data_mut(|data| {
        data.insert_temp(
            close_holes_limit_value_id(scene_key),
            clamp_close_holes_limit_mm(limit_mm),
        );
    });
}

fn clamp_close_holes_limit_mm(limit_mm: f32) -> f32 {
    if limit_mm.is_finite() {
        limit_mm.clamp(CLOSE_HOLES_LIMIT_MIN_MM, CLOSE_HOLES_LIMIT_MAX_MM)
    } else {
        CLOSE_HOLES_LIMIT_DEFAULT_MM
    }
}

pub(super) fn set_close_holes_limit_enabled(
    ctx: &egui::Context,
    scene_key: SceneKey,
    enabled: bool,
) {
    ctx.data_mut(|data| data.insert_temp(close_holes_limit_enabled_id(scene_key), enabled));
}

pub(super) fn close_holes_limit_enabled(ctx: &egui::Context, scene_key: SceneKey) -> bool {
    ctx.data(|data| data.get_temp::<bool>(close_holes_limit_enabled_id(scene_key)))
        .unwrap_or(false)
}

fn sculpt_tip_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_sculpt_tip", scene_key)
}

/// Sculpt tip selected for `scene_key`, or the default tip.
pub fn sculpt_tip(ctx: &egui::Context, scene_key: SceneKey) -> SculptTip {
    ctx.data(|data| data.get_temp::<SculptTip>(sculpt_tip_id(scene_key)))
        .unwrap_or_default()
}

/// Store the selected sculpt tip for `scene_key`.
pub fn set_sculpt_tip(ctx: &egui::Context, scene_key: SceneKey, tip: SculptTip) {
    ctx.data_mut(|data| data.insert_temp(sculpt_tip_id(scene_key), tip));
}

fn sculpt_radius_share_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_sculpt_radius_share", scene_key)
}

fn sculpt_strength_id(scene_key: SceneKey, kind: SculptToolKind) -> egui::Id {
    egui::Id::new(("occluview_sculpt_strength", scene_key, kind))
}

fn radius_share(tip: SculptTip, radius_mm: f32) -> f32 {
    let (min, max) = tip.radius_range_mm();
    ((radius_mm.clamp(min, max) - min) / (max - min)).clamp(0.0, 1.0)
}

fn default_radius_share() -> f32 {
    radius_share(SculptTip::Ball, SculptTip::Ball.default_radius_mm())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Catalog arithmetic uses decimal f64; the UI stores the nearest representable f32 radius."
)]
fn radius_for_share(tip: SculptTip, share: f32) -> f32 {
    let (min, max) = tip.radius_range_mm();
    let catalog_decimal =
        |value: f32| (f64::from(value) * CATALOG_DECIMAL_SCALE).round() / CATALOG_DECIMAL_SCALE;
    let min = catalog_decimal(min);
    let max = catalog_decimal(max);
    let step = catalog_decimal(SculptTip::radius_step_mm());
    let share = f64::from(share.clamp(0.0, 1.0));
    let raw = min + share * (max - min);
    let steps = ((raw - min) / step).round();
    (min + steps * step).clamp(min, max) as f32
}

/// Brush radius as a 0..=1 share of the tip's range, clamped on read.
pub fn sculpt_radius_share(ctx: &egui::Context, scene_key: SceneKey) -> f32 {
    ctx.data(|data| data.get_temp::<f32>(sculpt_radius_share_id(scene_key)))
        .filter(|share| share.is_finite())
        .map_or_else(default_radius_share, |share| share.clamp(0.0, 1.0))
}

/// Store the brush radius share clamped to 0..=1; a non-finite value stores the default.
pub fn set_sculpt_radius_share(ctx: &egui::Context, scene_key: SceneKey, share: f32) {
    let share = if share.is_finite() {
        share.clamp(0.0, 1.0)
    } else {
        default_radius_share()
    };
    ctx.data_mut(|data| data.insert_temp(sculpt_radius_share_id(scene_key), share));
}

/// Brush radius in millimeters for `tip`, derived from the stored share.
pub fn sculpt_radius_mm(ctx: &egui::Context, scene_key: SceneKey, tip: SculptTip) -> f32 {
    radius_for_share(tip, sculpt_radius_share(ctx, scene_key))
}

/// Store `radius_mm` as the scene's brush share for `tip`; out-of-range values clamp and
/// `NaN` stores the default.
pub fn set_sculpt_radius_mm(
    ctx: &egui::Context,
    scene_key: SceneKey,
    tip: SculptTip,
    radius_mm: f32,
) {
    set_sculpt_radius_share(ctx, scene_key, radius_share(tip, radius_mm));
}

/// Kernel strength for `kind` in the tool's range, clamped on read.
pub fn sculpt_strength(ctx: &egui::Context, scene_key: SceneKey, kind: SculptToolKind) -> f32 {
    let (min, max) = kind.strength_range();
    ctx.data(|data| data.get_temp::<f32>(sculpt_strength_id(scene_key, kind)))
        .filter(|strength| strength.is_finite())
        .unwrap_or_else(|| kind.default_strength())
        .clamp(min, max)
}

/// Store `strength` clamped to the tool's range; a non-finite value stores the default.
pub fn set_sculpt_strength(
    ctx: &egui::Context,
    scene_key: SceneKey,
    kind: SculptToolKind,
    strength: f32,
) {
    let (min, max) = kind.strength_range();
    let strength = if strength.is_finite() {
        strength.clamp(min, max)
    } else {
        kind.default_strength()
    };
    ctx.data_mut(|data| {
        data.insert_temp(sculpt_strength_id(scene_key, kind), strength);
    });
}

#[cfg(test)]
mod tests;
