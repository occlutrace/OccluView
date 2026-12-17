use super::*;
use crate::mesh_editor::overlay;

#[test]
#[expect(
    clippy::float_cmp,
    reason = "Persisted catalog values are exact slider values."
)]
fn sculpt_preferences_restore_selected_tip_radius_and_tool_values() {
    let ctx = egui::Context::default();
    let mut settings = Settings::default();
    settings.last_sculpt_tool = SculptToolKind::Smooth;
    settings.last_sculpt_tip = SculptTip::Knife;
    settings.sculpt_radii_mm = [0.75, 1.0, 0.7];
    settings.sculpt_radius_share = Some(0.155_555_56);
    settings.sculpt_strengths = [0.4, 0.3];

    restore_sculpt_preferences(&ctx, SceneKey::INITIAL, &mut settings);

    assert_eq!(
        overlay::sculpt_tip(&ctx, SceneKey::INITIAL),
        SculptTip::Knife
    );
    assert_eq!(
        overlay::sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Knife),
        0.6,
        "the exact normalized share takes precedence over the rounded snapshots"
    );
    assert_eq!(
        overlay::sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Ball),
        0.85
    );
    assert_eq!(
        overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::Smooth),
        0.3
    );

    let legacy_ctx = egui::Context::default();
    let mut legacy_settings = Settings::default();
    legacy_settings.last_sculpt_tip = SculptTip::Knife;
    legacy_settings.sculpt_radii_mm = [0.75, 0.6, 0.5];
    restore_sculpt_preferences(&legacy_ctx, SceneKey::INITIAL, &mut legacy_settings);
    assert_eq!(
        overlay::sculpt_radius_mm(&legacy_ctx, SceneKey::INITIAL, SculptTip::Knife),
        0.6,
        "legacy millimetres seed the share through the remembered tip"
    );

    settings.remember_sculpt_brush = false;
    restore_sculpt_preferences(&ctx, SceneKey::INITIAL, &mut settings);
    assert_eq!(settings.last_sculpt_tool, SculptToolKind::AddRemove);
    assert_eq!(
        overlay::sculpt_tip(&ctx, SceneKey::INITIAL),
        SculptTip::Ball
    );
}
