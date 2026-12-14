//! Live mesh-editor settings in egui temporary data, keyed by [`SceneKey`].
//!
//! A new scene starts from the built-in defaults. Sculpt setters clamp or
//! replace non-finite input; getters fall back to the built-in default when
//! nothing was stored or the stored value is non-finite.

use eframe::egui;

use crate::app::workspace::id::SceneKey;
use crate::sculpt::tool::{SculptTip, SculptToolKind};

/// Default Close Holes rim-perimeter limit in millimeters; the limit is off by default.
pub(super) const CLOSE_HOLES_LIMIT_DEFAULT_MM: f32 = 15.0;

/// Smallest Close Holes rim-perimeter limit the panel accepts, in millimeters.
pub(super) const CLOSE_HOLES_LIMIT_MIN_MM: f32 = 1.0;

/// Largest Close Holes rim-perimeter limit the panel accepts, in millimeters.
pub(super) const CLOSE_HOLES_LIMIT_MAX_MM: f32 = 100.0;

pub(super) fn scoped_id(label: &'static str, scene_key: SceneKey) -> egui::Id {
    egui::Id::new((label, scene_key))
}

fn close_holes_limit_value_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_close_holes_limit_mm", scene_key)
}

fn close_holes_limit_enabled_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_close_holes_limit_enabled", scene_key)
}

/// Close Holes rim-perimeter limit in millimeters, or `None` when off; rims
/// with a larger perimeter stay open.
pub(crate) fn close_holes_limit_mm(ctx: &egui::Context, scene_key: SceneKey) -> Option<f32> {
    close_holes_limit_enabled(ctx, scene_key).then(|| close_holes_limit_value_mm(ctx, scene_key))
}

/// Close Holes rim-perimeter value in millimeters, or the default when none was
/// stored. Ignores the enabled flag.
pub(super) fn close_holes_limit_value_mm(ctx: &egui::Context, scene_key: SceneKey) -> f32 {
    ctx.data(|data| data.get_temp::<f32>(close_holes_limit_value_id(scene_key)))
        .unwrap_or(CLOSE_HOLES_LIMIT_DEFAULT_MM)
}

/// Store the Close Holes rim-perimeter value in millimeters; the enabled flag is
/// separate. The mesh-edit kernel rejects a non-finite or non-positive limit.
pub(super) fn set_close_holes_limit_mm(ctx: &egui::Context, scene_key: SceneKey, limit_mm: f32) {
    ctx.data_mut(|data| data.insert_temp(close_holes_limit_value_id(scene_key), limit_mm));
}

/// Turn the Close Holes perimeter limit on or off; the stored limit stays.
pub(super) fn set_close_holes_limit_enabled(
    ctx: &egui::Context,
    scene_key: SceneKey,
    enabled: bool,
) {
    ctx.data_mut(|data| data.insert_temp(close_holes_limit_enabled_id(scene_key), enabled));
}

/// Whether the Close Holes perimeter limit is enabled for the scene; off when
/// nothing was stored.
pub(super) fn close_holes_limit_enabled(ctx: &egui::Context, scene_key: SceneKey) -> bool {
    ctx.data(|data| data.get_temp::<bool>(close_holes_limit_enabled_id(scene_key)))
        .unwrap_or(false)
}

fn sculpt_tip_id(scene_key: SceneKey) -> egui::Id {
    scoped_id("occluview_sculpt_tip", scene_key)
}

/// Brush tip selected for the scene; the default tip when nothing was stored.
pub(crate) fn sculpt_tip(ctx: &egui::Context, scene_key: SceneKey) -> SculptTip {
    ctx.data(|data| data.get_temp::<SculptTip>(sculpt_tip_id(scene_key)))
        .unwrap_or_default()
}

/// Select the scene's brush tip; the stored radius share is unchanged.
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

fn default_radius_share() -> f32 {
    radius_share(SculptTip::Ball, SculptTip::Ball.default_radius_mm())
}

#[expect(
    clippy::cast_possible_truncation,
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

/// Brush radius as a position in `0.0..=1.0` across the tip's selectable range;
/// the same share maps to a different millimeter radius for each tip.
pub(crate) fn sculpt_radius_share(ctx: &egui::Context, scene_key: SceneKey) -> f32 {
    ctx.data(|data| data.get_temp::<f32>(sculpt_radius_share_id(scene_key)))
        .filter(|share| share.is_finite())
        .map_or_else(|| default_radius_share(), |share| share.clamp(0.0, 1.0))
}

/// Store the radius position for the scene; non-finite values store the default share.
pub(crate) fn set_sculpt_radius_share(ctx: &egui::Context, scene_key: SceneKey, share: f32) {
    let share = if share.is_finite() {
        share.clamp(0.0, 1.0)
    } else {
        default_radius_share()
    };
    ctx.data_mut(|data| data.insert_temp(sculpt_radius_share_id(scene_key), share));
}

/// Brush radius in millimeters for `tip`, quantized to the tip's radius step.
pub(crate) fn sculpt_radius_mm(ctx: &egui::Context, scene_key: SceneKey, tip: SculptTip) -> f32 {
    radius_for_share(tip, sculpt_radius_share(ctx, scene_key))
}

/// Store `radius_mm` as the scene's brush share for `tip`; out-of-range values
/// clamp, `NaN` stores the default share, and every tip reads the same share.
pub(crate) fn set_sculpt_radius_mm(
    ctx: &egui::Context,
    scene_key: SceneKey,
    tip: SculptTip,
    radius_mm: f32,
) {
    set_sculpt_radius_share(ctx, scene_key, radius_share(tip, radius_mm));
}

/// Kernel strength for `kind` in the tool's range, clamped on read; it is unitless
/// and defaults come from the tool kind.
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

/// Store the kernel strength for `kind`; finite values clamp, non-finite use the default.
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
    #![expect(
        clippy::float_cmp,
        reason = "The tests compare radii written verbatim by the setters."
    )]

    use eframe::egui;

    use crate::app::workspace::id::SceneKey;
    use crate::sculpt::tool::{SculptTip, SculptToolKind};

    use super::{
        close_holes_limit_mm, close_holes_limit_value_mm, sculpt_radius_mm, sculpt_strength,
        sculpt_strength_id, sculpt_tip, set_close_holes_limit_enabled, set_close_holes_limit_mm,
        set_sculpt_radius_mm, set_sculpt_radius_share, set_sculpt_strength, set_sculpt_tip,
        CLOSE_HOLES_LIMIT_DEFAULT_MM,
    };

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

    #[test]
    fn sculpt_radius_settings_keep_live_values_finite_and_in_range() {
        let ctx = egui::Context::default();
        let key = SceneKey::INITIAL;
        let tip = SculptTip::Ball;
        let default_radius = tip.default_radius_mm();
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            set_sculpt_radius_share(&ctx, key, invalid);
            assert_eq!(sculpt_radius_mm(&ctx, key, tip), default_radius);
            ctx.data_mut(|data| data.insert_temp(super::sculpt_radius_share_id(key), invalid));
            assert_eq!(sculpt_radius_mm(&ctx, key, tip), default_radius);
        }

        let (min, max) = tip.radius_range_mm();
        set_sculpt_radius_share(&ctx, key, 2.0);
        assert_eq!(sculpt_radius_mm(&ctx, key, tip), max);
        set_sculpt_radius_share(&ctx, key, -1.0);
        assert_eq!(sculpt_radius_mm(&ctx, key, tip), min);
        set_sculpt_radius_mm(&ctx, key, tip, f32::NAN);
        assert_eq!(sculpt_radius_mm(&ctx, key, tip), default_radius);
        set_sculpt_radius_mm(&ctx, key, tip, f32::INFINITY);
        assert_eq!(sculpt_radius_mm(&ctx, key, tip), max);
    }

    #[test]
    fn disabling_the_close_holes_limit_keeps_the_stored_value() {
        let ctx = egui::Context::default();
        let key = SceneKey::INITIAL;
        set_close_holes_limit_mm(&ctx, key, 42.0);
        set_close_holes_limit_enabled(&ctx, key, true);
        assert_eq!(close_holes_limit_mm(&ctx, key), Some(42.0));
        set_close_holes_limit_enabled(&ctx, key, false);
        assert_eq!(close_holes_limit_mm(&ctx, key), None);
        assert_eq!(close_holes_limit_value_mm(&ctx, key), 42.0);
    }

    #[test]
    fn sculpt_strength_keeps_live_settings_finite_and_in_range() {
        let ctx = egui::Context::default();
        for kind in [SculptToolKind::AddRemove, SculptToolKind::Smooth] {
            for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                set_sculpt_strength(&ctx, SceneKey::INITIAL, kind, invalid);
                assert_eq!(
                    sculpt_strength(&ctx, SceneKey::INITIAL, kind),
                    kind.default_strength()
                );
                ctx.data_mut(|data| {
                    data.insert_temp(sculpt_strength_id(SceneKey::INITIAL, kind), invalid)
                });
                assert_eq!(
                    sculpt_strength(&ctx, SceneKey::INITIAL, kind),
                    kind.default_strength()
                );
            }
            let (min, max) = kind.strength_range();
            for (input, expected) in [
                (-1.0, min),
                (2.0, max),
                (kind.default_strength(), kind.default_strength()),
            ] {
                set_sculpt_strength(&ctx, SceneKey::INITIAL, kind, input);
                assert_eq!(sculpt_strength(&ctx, SceneKey::INITIAL, kind), expected);
            }
        }
    }

    #[test]
    fn mesh_editor_live_settings_are_isolated_by_scene_lifetime() {
        let ctx = egui::Context::default();
        let first = SceneKey::INITIAL;
        let second = SceneKey::from_raw_for_test(2, 2).expect("nonzero scene identity");

        set_sculpt_radius_mm(&ctx, first, SculptTip::Ball, 1.25);
        set_sculpt_strength(&ctx, first, SculptToolKind::AddRemove, 0.6);
        set_sculpt_tip(&ctx, first, SculptTip::Knife);
        set_close_holes_limit_enabled(&ctx, first, true);
        set_close_holes_limit_mm(&ctx, first, 21.0);

        assert_eq!(sculpt_radius_mm(&ctx, first, SculptTip::Ball), 1.25);
        assert_eq!(sculpt_strength(&ctx, first, SculptToolKind::AddRemove), 0.6);
        assert_eq!(sculpt_tip(&ctx, first), SculptTip::Knife);
        assert_eq!(close_holes_limit_mm(&ctx, first), Some(21.0));

        assert_eq!(
            sculpt_radius_mm(&ctx, second, SculptTip::Ball),
            SculptTip::Ball.default_radius_mm()
        );
        assert_eq!(
            sculpt_strength(&ctx, second, SculptToolKind::AddRemove),
            SculptToolKind::AddRemove.default_strength()
        );
        assert_eq!(sculpt_tip(&ctx, second), SculptTip::default());
        assert_eq!(close_holes_limit_mm(&ctx, second), None);
        set_close_holes_limit_enabled(&ctx, second, true);
        assert_eq!(
            close_holes_limit_mm(&ctx, second),
            Some(CLOSE_HOLES_LIMIT_DEFAULT_MM)
        );
    }
}
