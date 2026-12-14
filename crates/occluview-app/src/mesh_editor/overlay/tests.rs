#![expect(clippy::float_cmp, reason = "tests compare brush settings written verbatim")]
#![expect(clippy::expect_used, reason = "accesskit nodes are located by name in the rendered frame")]

use super::{
    close_holes_limit_mm, close_holes_limit_value_id, scoped_id, sculpt_radius_mm, sculpt_strength,
    sculpt_tip, set_close_holes_limit_enabled, set_sculpt_radius_mm, set_sculpt_strength,
    set_sculpt_tip, CLOSE_HOLES_LIMIT_DEFAULT_MM,
};
use super::{EditorTab, MeshEditorAction, MeshEditorPanelState};
use crate::app::workspace::id::SceneKey;
use crate::sculpt::tool::{SculptTip, SculptToolKind};
use eframe::egui;

fn panel_frame(
    ctx: &egui::Context,
    state: &super::MeshEditorPanelState,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Option<super::MeshEditorAction>) {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 1024.0));
    let mut action = None;
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events,
            ..Default::default()
        },
        |ui| {
            ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            action = super::show(
                ui.ctx(),
                SceneKey::INITIAL,
                viewport,
                state.clone(),
                &crate::i18n::LocaleManager::for_tests(),
            );
        },
    );
    (output, action)
}

fn control_bounds(
    output: &egui::FullOutput,
    label: &str,
    role: egui::accesskit::Role,
) -> egui::Rect {
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("control tree");
    let bounds = update
        .nodes
        .iter()
        .find_map(|(_, node)| {
            let name = node.label().map_or_else(
                || {
                    node.labelled_by()
                        .iter()
                        .filter_map(|id| {
                            update
                                .nodes
                                .iter()
                                .find(|(candidate, _)| candidate == id)
                                .and_then(|(_, label)| label.value())
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                },
                str::to_owned,
            );
            (node.role() == role && name == label)
                .then(|| node.bounds())
                .flatten()
        })
        .expect("named control bounds");
    let min = glam::DVec2::new(bounds.x0, bounds.y0).as_vec2();
    let max = glam::DVec2::new(bounds.x1, bounds.y1).as_vec2();
    egui::Rect::from_min_max(egui::pos2(min.x, min.y), egui::pos2(max.x, max.y))
}

fn click_panel_control(
    state: &super::MeshEditorPanelState,
    label: &str,
) -> Option<super::MeshEditorAction> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    click_live_control(&ctx, state, label, egui::accesskit::Role::Button)
}

fn click_live_control(
    ctx: &egui::Context,
    state: &super::MeshEditorPanelState,
    label: &str,
    role: egui::accesskit::Role,
) -> Option<super::MeshEditorAction> {
    for _ in 0..2 {
        panel_frame(ctx, state, vec![])
            .0
            .drop_without_applying_deltas();
    }
    let (output, _) = panel_frame(ctx, state, vec![]);
    let point = control_bounds(&output, label, role).center();
    output.drop_without_applying_deltas();
    let mut action = None;
    for pressed in [true, false] {
        let (output, emitted) = panel_frame(
            ctx,
            state,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        output.drop_without_applying_deltas();
        action = action.or(emitted);
    }
    action
}

#[test]
fn close_holes_requires_a_visible_face_selection() {
    assert_eq!(
        click_panel_control(&super::MeshEditorPanelState::default(), "Close holes"),
        None,
        "a repair needing selected rim faces must be disabled without marks",
    );
    assert_eq!(
        click_panel_control(
            &super::MeshEditorPanelState {
                selected_face_count: 1,
                ..Default::default()
            },
            "Close holes"
        ),
        Some(super::MeshEditorAction::CloseHoles),
    );
}

#[test]
fn the_window_opens_clear_of_the_status_row() {
    let ctx = egui::Context::default();
    let state = super::MeshEditorPanelState::default();
    for _ in 0..3 {
        let (mut output, _) = panel_frame(&ctx, &state, Vec::new());
        output.textures_delta.clear();
    }
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 1024.0));
    let window = ctx
        .memory(|memory| {
            memory.area_rect(scoped_id("occluview_mesh_editor_window", SceneKey::INITIAL))
        })
        .expect("the window was laid out");
    let status = crate::ui::app_chrome::status_overlay_rect(viewport);
    assert!(
        window.bottom() <= status.top(),
        "the window ({window:?}) covers the status row ({status:?})"
    );
}

#[test]
fn edit_mesh_buttons_emit_their_actions_on_pointer_clicks() {
    let state = MeshEditorPanelState {
        selected_face_count: 1,
        can_undo: true,
        can_redo: true,
        through_mesh: true,
        ..Default::default()
    };
    for (label, expected) in [
        (
            "Mesh Editing",
            MeshEditorAction::SwitchTab(EditorTab::EditMesh),
        ),
        ("Sculpt", MeshEditorAction::SwitchTab(EditorTab::Sculpt)),
        (
            "Cancel the session (edits are reverted)",
            MeshEditorAction::Cancel,
        ),
        ("Lasso", MeshEditorAction::ToggleLasso),
        ("Object", MeshEditorAction::ToggleObject),
        ("Surface", MeshEditorAction::ToggleThroughMesh),
        ("All", MeshEditorAction::SelectAll),
        ("None", MeshEditorAction::ClearSelection),
        ("Invert", MeshEditorAction::InvertSelection),
        ("Delete", MeshEditorAction::Delete),
        ("Crop", MeshEditorAction::Crop),
        ("Cut", MeshEditorAction::Cut),
        ("Separate", MeshEditorAction::Separate),
        ("Close holes", MeshEditorAction::CloseHoles),
        ("Undo", MeshEditorAction::Undo),
        ("Redo", MeshEditorAction::Redo),
        ("Cancel", MeshEditorAction::Cancel),
        ("Done", MeshEditorAction::Done),
    ] {
        assert_eq!(
            click_panel_control(&state, label),
            Some(expected),
            "{label}"
        );
    }
    assert_eq!(click_panel_control(&state, "Through"), None);
    let surface_state = MeshEditorPanelState {
        through_mesh: false,
        ..state
    };
    assert_eq!(
        click_panel_control(&surface_state, "Through"),
        Some(MeshEditorAction::ToggleThroughMesh)
    );
    assert_eq!(click_panel_control(&surface_state, "Surface"), None);
}

#[test]
fn edit_mesh_controls_respect_busy_and_sculpt_pending_gates() {
    for state in [
        MeshEditorPanelState {
            selected_face_count: 1,
            can_undo: true,
            can_redo: true,
            busy: true,
            ..Default::default()
        },
        MeshEditorPanelState {
            selected_face_count: 1,
            can_undo: true,
            can_redo: true,
            sculpt_pending: true,
            ..Default::default()
        },
    ] {
        for label in [
            "Lasso",
            "Object",
            "Surface",
            "Through",
            "All",
            "None",
            "Invert",
            "Delete",
            "Crop",
            "Cut",
            "Separate",
            "Close holes",
            "Undo",
            "Redo",
        ] {
            assert_eq!(
                click_panel_control(&state, label),
                None,
                "{label}, {state:?}"
            );
        }
        for (label, action) in [
            ("Done", MeshEditorAction::Done),
            ("Cancel", MeshEditorAction::Cancel),
        ] {
            let expected = (!state.busy).then_some(action);
            assert_eq!(
                click_panel_control(&state, label),
                expected,
                "{label}, {state:?}"
            );
        }
    }
    let state = MeshEditorPanelState::default();
    for label in ["Delete", "Crop", "Cut", "Separate", "Undo", "Redo"] {
        assert_eq!(
            click_panel_control(&state, label),
            None,
            "{label} without selection/history"
        );
    }
    let state = MeshEditorPanelState {
        object_mode: true,
        ..Default::default()
    };
    for label in ["Surface", "Through"] {
        assert_eq!(
            click_panel_control(&state, label),
            None,
            "{label} in Object mode"
        );
    }
}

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
            let state = super::MeshEditorPanelState {
                active_tab: super::EditorTab::Sculpt,
                sculpt_pending: pending,
                ..Default::default()
            };
            let label = crate::i18n::LocaleManager::for_tests().tr(tip.label_key());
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
        let state = super::MeshEditorPanelState {
            busy,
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
    let state = super::MeshEditorPanelState {
        active_tab: super::EditorTab::Sculpt,
        ..Default::default()
    };
    let share = 0.37;
    super::set_sculpt_radius_share(&ctx, SceneKey::INITIAL, share);
    for tip in SculptTip::ALL {
        set_sculpt_tip(&ctx, SceneKey::INITIAL, tip);
        panel_frame(&ctx, &state, vec![])
            .0
            .drop_without_applying_deltas();
        assert_eq!(
            super::sculpt_radius_share(&ctx, SceneKey::INITIAL),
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
            let state = super::MeshEditorPanelState {
                active_tab: super::EditorTab::Sculpt,
                sculpt_armed: Some(SculptToolKind::AddRemove),
                sculpt_pending: pending,
                ..Default::default()
            };
            super::set_sculpt_radius_share(&ctx, SceneKey::INITIAL, 0.37);
            for _ in 0..2 {
                panel_frame(&ctx, &state, vec![])
                    .0
                    .drop_without_applying_deltas();
            }
            let (output, _) = panel_frame(&ctx, &state, vec![]);
            let bounds = control_bounds(&output, label, egui::accesskit::Role::Slider);
            output.drop_without_applying_deltas();
            let point = egui::pos2(bounds.right() - 10.0, bounds.center().y);
            let size_before = super::sculpt_radius_share(&ctx, SceneKey::INITIAL);
            let force_before =
                sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove);
            for pressed in [true, false] {
                let (output, action) = panel_frame(
                    &ctx,
                    &state,
                    vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
                output.drop_without_applying_deltas();
                assert_eq!(action, None);
            }
            assert_eq!(
                super::sculpt_radius_share(&ctx, SceneKey::INITIAL) != size_before,
                !pending && label == "size"
            );
            assert_eq!(
                sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove)
                    != force_before,
                !pending && label == "force"
            );
        }
    }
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
                data.insert_temp(super::sculpt_strength_id(SceneKey::INITIAL, kind), invalid)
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
    ctx.data_mut(|data| data.insert_temp(close_holes_limit_value_id(first), 21.0_f32));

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
    assert_ne!(
        scoped_id("mesh-editor", first),
        scoped_id("mesh-editor", second)
    );
}
