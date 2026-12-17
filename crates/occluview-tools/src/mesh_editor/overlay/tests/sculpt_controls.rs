//! Sculpt and setting control tests for the mesh editor overlay.

use super::super::settings::set_sculpt_strength;
use super::*;

#[test]
fn sculpt_buttons_emit_their_actions_on_pointer_clicks() {
    let state = MeshEditorPanelState {
        active_tab: EditorTab::Sculpt,
        ..Default::default()
    };
    for (label, kind) in [
        ("Add / Remove  [1]", SculptToolKind::AddRemove),
        ("Smooth  [2]", SculptToolKind::Smooth),
    ] {
        assert_eq!(
            click_panel_control(&state, label),
            Some(MeshEditorAction::ToggleSculpt(kind))
        );
    }
}

#[test]
fn sculpt_tip_clicks_change_live_settings_only_when_enabled() {
    for pending in [false, true] {
        for tip in SculptTip::ALL {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let previous = if tip == SculptTip::Ball {
                SculptTip::Knife
            } else {
                SculptTip::Ball
            };
            set_sculpt_tip(&ctx, SceneKey::INITIAL, previous);
            let state = MeshEditorPanelState {
                active_tab: EditorTab::Sculpt,
                status: MeshEditorStatusState {
                    sculpt_pending: pending,
                    ..Default::default()
                },
                ..Default::default()
            };
            let label = LocaleManager::for_tests().tr(tip.label_key());
            assert_eq!(
                click_live_control(&ctx, &state, &label, egui::accesskit::Role::Button),
                None
            );
            assert_eq!(
                sculpt_tip(&ctx, SceneKey::INITIAL),
                if pending { previous } else { tip }
            );
        }
    }
}

#[test]
fn close_holes_limit_clicks_toggle_the_live_option_only_when_enabled() {
    for busy in [false, true] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let state = MeshEditorPanelState {
            status: MeshEditorStatusState {
                busy,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            click_live_control(&ctx, &state, "limit", egui::accesskit::Role::CheckBox),
            None
        );
        assert_eq!(
            close_holes_limit_mm(&ctx, SceneKey::INITIAL),
            (!busy).then_some(CLOSE_HOLES_LIMIT_DEFAULT_MM)
        );
        assert_eq!(
            click_live_control(&ctx, &state, "limit", egui::accesskit::Role::CheckBox),
            None
        );
        assert_eq!(close_holes_limit_mm(&ctx, SceneKey::INITIAL), None);
    }
}

#[test]
fn sculpt_panel_rendering_preserves_normalized_brush_size() {
    let ctx = egui::Context::default();
    let state = MeshEditorPanelState {
        active_tab: EditorTab::Sculpt,
        ..Default::default()
    };
    let share = 0.37;
    set_sculpt_radius_share(&ctx, SceneKey::INITIAL, share);
    for tip in SculptTip::ALL {
        set_sculpt_tip(&ctx, SceneKey::INITIAL, tip);
        panel_frame(&ctx, &state, vec![])
            .0
            .drop_without_applying_deltas();
        assert_eq!(
            sculpt_radius_share(&ctx, SceneKey::INITIAL),
            share,
            "rendering {tip:?} must preserve the user's size share"
        );
    }
}

#[test]
fn sculpt_sliders_update_live_settings_only_on_enabled_pointer_input() {
    for pending in [false, true] {
        for label in ["size", "force"] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let state = MeshEditorPanelState {
                active_tab: EditorTab::Sculpt,
                sculpt_armed: Some(SculptToolKind::AddRemove),
                status: MeshEditorStatusState {
                    sculpt_pending: pending,
                    ..Default::default()
                },
                ..Default::default()
            };
            set_sculpt_radius_share(&ctx, SceneKey::INITIAL, 0.37);
            for _ in 0..2 {
                panel_frame(&ctx, &state, vec![])
                    .0
                    .drop_without_applying_deltas();
            }
            let (output, _) = panel_frame(&ctx, &state, vec![]);
            let bounds = control_bounds(&output, label, egui::accesskit::Role::Slider);
            output.drop_without_applying_deltas();
            let point = egui::pos2(bounds.right() - 10.0, bounds.center().y);
            let size_before = sculpt_radius_share(&ctx, SceneKey::INITIAL);
            let force_before = sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove);
            for pressed in [true, false] {
                let (output, action) =
                    panel_frame(&ctx, &state, primary_pointer_event(point, pressed));
                output.drop_without_applying_deltas();
                assert_eq!(action, None);
            }
            assert_eq!(
                sculpt_radius_share(&ctx, SceneKey::INITIAL) != size_before,
                !pending && label == "size"
            );
            assert_eq!(
                sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove) != force_before,
                !pending && label == "force"
            );
        }
    }
}

#[test]
fn sculpt_strength_is_isolated_by_tool_kind() {
    let ctx = egui::Context::default();
    set_sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove, 0.9);
    assert_eq!(
        sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        0.9
    );
    assert_eq!(
        sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::Smooth),
        SculptToolKind::Smooth.default_strength()
    );
}
