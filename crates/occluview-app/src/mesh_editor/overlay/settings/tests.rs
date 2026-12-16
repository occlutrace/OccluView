//! Tests for mesh editor overlay setting accessors and limits.

#![expect(
    clippy::float_cmp,
    reason = "The tests compare settings values written verbatim."
)]

use eframe::egui;

use crate::app::workspace::id::SceneKey;
use crate::sculpt::tool::{SculptTip, SculptToolKind};

use super::{
    CLOSE_HOLES_LIMIT_DEFAULT_MM, CLOSE_HOLES_LIMIT_MAX_MM, CLOSE_HOLES_LIMIT_MIN_MM,
    close_holes_limit_mm, close_holes_limit_value_mm, sculpt_radius_mm, sculpt_strength,
    sculpt_strength_id, sculpt_tip, set_close_holes_limit_enabled, set_close_holes_limit_mm,
    set_sculpt_radius_mm, set_sculpt_radius_share, set_sculpt_strength, set_sculpt_tip,
};

#[test]
fn switching_sculpt_tips_preserves_the_normalized_radius_share() {
    let ctx = egui::Context::default();
    assert_eq!(
        sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Ball),
        0.75
    );
    assert_eq!(
        sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Knife),
        0.55,
        "the initial Ball radius's normalized share transfers to Knife"
    );
    assert_eq!(
        sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Cylinder),
        0.5
    );

    set_sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Ball, 1.25);
    assert_eq!(
        sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Knife),
        0.85
    );
    assert_eq!(
        sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Cylinder),
        0.7
    );

    set_sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Knife, 1.0);
    assert_eq!(
        sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Ball),
        1.5
    );
    assert_eq!(
        sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Cylinder),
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
fn close_holes_limit_keeps_live_values_finite_and_in_range() {
    let ctx = egui::Context::default();
    let key = SceneKey::INITIAL;
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        set_close_holes_limit_mm(&ctx, key, invalid);
        assert_eq!(
            close_holes_limit_value_mm(&ctx, key),
            CLOSE_HOLES_LIMIT_DEFAULT_MM
        );
        ctx.data_mut(|data| {
            data.insert_temp(super::close_holes_limit_value_id(key), invalid);
        });
        assert_eq!(
            close_holes_limit_value_mm(&ctx, key),
            CLOSE_HOLES_LIMIT_DEFAULT_MM
        );
    }
    set_close_holes_limit_mm(&ctx, key, f32::MAX);
    assert_eq!(
        close_holes_limit_value_mm(&ctx, key),
        CLOSE_HOLES_LIMIT_MAX_MM
    );
    set_close_holes_limit_mm(&ctx, key, -1.0);
    assert_eq!(
        close_holes_limit_value_mm(&ctx, key),
        CLOSE_HOLES_LIMIT_MIN_MM
    );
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
