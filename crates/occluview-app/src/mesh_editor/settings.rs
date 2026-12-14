//! Live mesh-editor settings in egui temporary data, keyed by [`SceneKey`].
//!
//! A new scene starts from the built-in defaults. Sculpt setters clamp or
//! replace non-finite input; getters fall back to the built-in default when
//! nothing was stored.

use eframe::egui;

use crate::app::workspace::id::SceneKey;

use crate::sculpt::sculpt_tool::{SculptTip, SculptToolKind};

/// Default Close Holes rim-perimeter limit in millimeters; the limit is off by default.
pub(crate) const CLOSE_HOLES_LIMIT_DEFAULT_MM: f32 = 15.0;
/// Smallest Close Holes rim-perimeter limit the panel accepts, in millimeters.
pub(crate) const CLOSE_HOLES_LIMIT_MIN_MM: f32 = 1.0;
/// Largest Close Holes rim-perimeter limit the panel accepts, in millimeters.
pub(crate) const CLOSE_HOLES_LIMIT_MAX_MM: f32 = 100.0;

pub(super) fn scoped_id(label: &'static str, scene_key: SceneKey) -> egui::Id {
    egui::Id::new((label, scene_key))
}

pub(super) fn close_holes_limit_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_close_holes_limit_mm", scene_key)
}

fn close_holes_limit_enabled_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_close_holes_limit_enabled", scene_key)
}

/// Close Holes rim-perimeter limit in millimeters, or `None` when off.
pub(crate) fn close_holes_limit_mm(ctx: &egui::Context, scene_key: SceneKey) -> Option<f32> {
    close_holes_limit_enabled(ctx, scene_key).then(|| close_holes_limit_value_mm(ctx, scene_key))
}

/// Close Holes rim-perimeter value in millimeters, or the default when none was
/// stored. Ignores the enabled flag.
pub(crate) fn close_holes_limit_value_mm(ctx: &egui::Context, scene_key: SceneKey) -> f32 {
    ctx.data(|data| data.get_temp::<f32>(close_holes_limit_id(scene_key)))
        .unwrap_or(CLOSE_HOLES_LIMIT_DEFAULT_MM)
}

/// Store the Close Holes rim-perimeter value in millimeters; the enabled flag
/// is separate.
pub(crate) fn set_close_holes_limit_mm(ctx: &egui::Context, scene_key: SceneKey, limit_mm: f32) {
    ctx.data_mut(|data| data.insert_temp(close_holes_limit_id(scene_key), limit_mm));
}

pub(crate) fn set_close_holes_limit_enabled(
    ctx: &egui::Context,
    scene_key: SceneKey,
    enabled: bool,
) {
    ctx.data_mut(|data| data.insert_temp(close_holes_limit_enabled_id(scene_key), enabled));
}

pub(crate) fn close_holes_limit_enabled(ctx: &egui::Context, scene_key: SceneKey) -> bool {
    ctx.data(|data| data.get_temp::<bool>(close_holes_limit_enabled_id(scene_key)))
        .unwrap_or(false)
}

fn sculpt_tip_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_sculpt_tip", scene_key)
}

pub(crate) fn sculpt_tip(ctx: &egui::Context, scene_key: SceneKey) -> SculptTip {
    ctx.data(|data| data.get_temp::<SculptTip>(scoped_id("occluview_sculpt_tip", scene_key)))
        .unwrap_or_default()
}

pub(crate) fn set_sculpt_tip(ctx: &egui::Context, scene_key: SceneKey, tip: SculptTip) {
    ctx.data_mut(|data| data.insert_temp(sculpt_tip_id(scene_key), tip));
}

fn sculpt_radius_share_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_sculpt_radius_share", scene_key)
}

pub(super) fn sculpt_strength_id(scene_key: SceneKey, kind: SculptToolKind) -> egui::Id {
    egui::Id::new(("occluview_sculpt_strength", scene_key, kind))
}

fn radius_share(tip: SculptTip, radius_mm: f32) -> f32 {
    let (min, max) = tip.radius_range_mm();
    ((radius_mm.clamp(min, max) - min) / (max - min)).clamp(0.0, 1.0)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Catalog arithmetic uses decimal f64; the UI stores the nearest representable f32 radius."
)]
fn radius_for_share(tip: SculptTip, share: f32) -> f32 {
    let (min, max) = tip.radius_range_mm();
    let catalog_decimal = |value: f32| (f64::from(value) * 1_000_000.0).round() / 1_000_000.0;
    let min = catalog_decimal(min);
    let max = catalog_decimal(max);
    let step = catalog_decimal(SculptTip::radius_step_mm());
    let share = f64::from(share.clamp(0.0, 1.0));
    let raw = min + share * (max - min);
    let steps = ((raw - min) / step).round();
    (min + steps * step).clamp(min, max) as f32
}

/// Normalized brush size in `0.0..=1.0`, kept per scene.
pub(crate) fn sculpt_radius_share(ctx: &egui::Context, scene_key: SceneKey) -> f32 {
    ctx.data(|data| data.get_temp::<f32>(sculpt_radius_share_id(scene_key)))
        .filter(|share| share.is_finite())
        .map_or_else(
            || radius_share(SculptTip::Ball, SculptTip::Ball.default_radius_mm()),
            |share| share.clamp(0.0, 1.0),
        )
}

pub(crate) fn set_sculpt_radius_share(ctx: &egui::Context, scene_key: SceneKey, share: f32) {
    let share = if share.is_finite() {
        share.clamp(0.0, 1.0)
    } else {
        radius_share(SculptTip::Ball, SculptTip::Ball.default_radius_mm())
    };
    ctx.data_mut(|data| data.insert_temp(sculpt_radius_share_id(scene_key), share));
}

/// Brush radius in millimeters for `tip`, quantized to the tip's radius step.
pub(crate) fn sculpt_radius_mm(ctx: &egui::Context, scene_key: SceneKey, tip: SculptTip) -> f32 {
    radius_for_share(tip, sculpt_radius_share(ctx, scene_key))
}

/// Store `radius_mm` as the scene's normalized brush share for `tip`; finite
/// values outside the tip's range clamp, and every tip reads the same share.
pub(crate) fn set_sculpt_radius_mm(
    ctx: &egui::Context,
    scene_key: SceneKey,
    tip: SculptTip,
    radius_mm: f32,
) {
    set_sculpt_radius_share(ctx, scene_key, radius_share(tip, radius_mm));
}

/// Kernel strength for `kind`, clamped to its range; defaults come from the tool kind.
pub(crate) fn sculpt_strength(
    ctx: &egui::Context,
    scene_key: SceneKey,
    kind: SculptToolKind,
) -> f32 {
    let (min, max) = kind.strength_range();
    ctx.data(|data| data.get_temp::<f32>(sculpt_strength_id(scene_key, kind)))
        .filter(|strength| strength.is_finite())
        .unwrap_or_else(|| kind.default_strength())
        .clamp(min, max)
}

pub(crate) fn set_sculpt_strength(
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
mod tests {
    #![allow(clippy::float_cmp)]

    use super::{sculpt_radius_mm, set_sculpt_radius_mm};
    use crate::app::workspace::id::SceneKey;
    use crate::sculpt::sculpt_tool::SculptTip;
    use eframe::egui;

    #[test]
    fn switching_sculpt_tips_preserves_the_normalized_radius_share() {
        let ctx = egui::Context::default();
        assert_eq!(
            sculpt_radius_mm(
                &ctx,
                SceneKey::INITIAL,
                SculptTip::Ball
            ),
            0.75
        );
        assert_eq!(
            sculpt_radius_mm(
                &ctx,
                SceneKey::INITIAL,
                SculptTip::Knife
            ),
            0.55,
            "the initial Ball radius's normalized share transfers to Knife"
        );
        assert_eq!(
            sculpt_radius_mm(
                &ctx,
                SceneKey::INITIAL,
                SculptTip::Cylinder
            ),
            0.5
        );

        set_sculpt_radius_mm(
            &ctx,
            SceneKey::INITIAL,
            SculptTip::Ball,
            1.25,
        );
        assert_eq!(
            sculpt_radius_mm(
                &ctx,
                SceneKey::INITIAL,
                SculptTip::Knife
            ),
            0.85
        );
        assert_eq!(
            sculpt_radius_mm(
                &ctx,
                SceneKey::INITIAL,
                SculptTip::Cylinder
            ),
            0.7
        );

        set_sculpt_radius_mm(
            &ctx,
            SceneKey::INITIAL,
            SculptTip::Knife,
            1.0,
        );
        assert_eq!(
            sculpt_radius_mm(
                &ctx,
                SceneKey::INITIAL,
                SculptTip::Ball
            ),
            1.5
        );
        assert_eq!(
            sculpt_radius_mm(
                &ctx,
                SceneKey::INITIAL,
                SculptTip::Cylinder
            ),
            0.85
        );
    }
}
