//! Tests for mesh editor overlay tabs, selection, sculpt controls and commit bar.

use eframe::egui;
use glam::DVec2;

use crate::i18n::LocaleManager;
use crate::ids::SceneKey;
use crate::sculpt::tool::{SculptTip, SculptToolKind};
use crate::ui::status_row::status_overlay_rect;

use super::sculpt_section::sculpt;
use super::sections::{close_holes, selection, selection_commands, tab_strip};
use super::session::{commit_bar, status_line};
use super::settings::{
    CLOSE_HOLES_LIMIT_DEFAULT_MM, close_holes_limit_mm, scoped_id, sculpt_radius_share,
    sculpt_strength, sculpt_tip, set_sculpt_radius_share, set_sculpt_tip,
};
use super::{
    EditorTab, MeshEditorAction, MeshEditorHistoryState, MeshEditorPanelState,
    MeshEditorSelectionState, MeshEditorStatusState,
};

fn panel_viewport() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 1024.0))
}

fn panel_frame(
    ctx: &egui::Context,
    state: &MeshEditorPanelState,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Option<MeshEditorAction>) {
    let viewport = panel_viewport();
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
                &LocaleManager::for_tests(),
            );
        },
    );
    (output, action)
}

/// Pointer move followed by a primary-button press or release at `point`.
fn primary_pointer_event(point: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(point),
        egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        },
    ]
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
    let min = DVec2::new(bounds.x0, bounds.y0).as_vec2();
    let max = DVec2::new(bounds.x1, bounds.y1).as_vec2();
    egui::Rect::from_min_max(egui::pos2(min.x, min.y), egui::pos2(max.x, max.y))
}

fn click_panel_control(state: &MeshEditorPanelState, label: &str) -> Option<MeshEditorAction> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    click_live_control(&ctx, state, label, egui::accesskit::Role::Button)
}

fn click_live_control(
    ctx: &egui::Context,
    state: &MeshEditorPanelState,
    label: &str,
    role: egui::accesskit::Role,
) -> Option<MeshEditorAction> {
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
        let (output, emitted) = panel_frame(ctx, state, primary_pointer_event(point, pressed));
        output.drop_without_applying_deltas();
        action = action.or(emitted);
    }
    action
}

#[test]
fn close_holes_requires_a_visible_face_selection() {
    assert_eq!(
        click_panel_control(&MeshEditorPanelState::default(), "Close holes"),
        None,
        "a repair needing selected rim faces must be disabled without marks",
    );
    assert_eq!(
        click_panel_control(
            &MeshEditorPanelState {
                selected_face_count: 1,
                ..Default::default()
            },
            "Close holes"
        ),
        Some(MeshEditorAction::CloseHoles),
    );
}

#[test]
fn close_cross_does_not_cancel_while_busy() {
    assert_eq!(
        click_panel_control(
            &MeshEditorPanelState {
                status: MeshEditorStatusState {
                    busy: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            "Cancel the session (edits are reverted)"
        ),
        None,
        "the close cross respects the busy gate"
    );
}

#[test]
fn the_window_opens_clear_of_the_status_row() {
    let ctx = egui::Context::default();
    let state = MeshEditorPanelState::default();
    for _ in 0..3 {
        let (mut output, _) = panel_frame(&ctx, &state, Vec::new());
        output.textures_delta.clear();
    }
    let viewport = panel_viewport();
    let window = ctx
        .memory(|memory| {
            memory.area_rect(scoped_id("occluview_mesh_editor_window", SceneKey::INITIAL))
        })
        .expect("the window was laid out");
    let status = status_overlay_rect(viewport);
    assert!(
        window.bottom() <= status.top(),
        "the window ({window:?}) covers the status row ({status:?})"
    );
}

#[test]
fn edit_mesh_buttons_emit_their_actions_on_pointer_clicks() {
    let state = MeshEditorPanelState {
        selected_face_count: 1,
        history: MeshEditorHistoryState {
            undo: true,
            redo: true,
        },
        selection: MeshEditorSelectionState {
            through_mesh: true,
            ..Default::default()
        },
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
    let mut surface_state = state.clone();
    surface_state.selection.through_mesh = false;
    assert_eq!(
        click_panel_control(&surface_state, "Through"),
        Some(MeshEditorAction::ToggleThroughMesh)
    );
    assert_eq!(click_panel_control(&surface_state, "Surface"), None);
}

const EDIT_CONTROLS: &[&str] = &[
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
];

fn gated_panel_states() -> [MeshEditorPanelState; 2] {
    let history = MeshEditorHistoryState {
        undo: true,
        redo: true,
    };
    [
        MeshEditorPanelState {
            selected_face_count: 1,
            history: history.clone(),
            status: MeshEditorStatusState {
                busy: true,
                ..Default::default()
            },
            ..Default::default()
        },
        MeshEditorPanelState {
            selected_face_count: 1,
            history: history.clone(),
            status: MeshEditorStatusState {
                sculpt_pending: true,
                ..Default::default()
            },
            ..Default::default()
        },
    ]
}

fn assert_controls_disabled(state: &MeshEditorPanelState, labels: &[&str]) {
    for label in labels {
        assert_eq!(
            click_panel_control(state, label),
            None,
            "{label}, {state:?}"
        );
    }
}

#[test]
fn edit_mesh_controls_respect_busy_and_sculpt_pending_gates() {
    for state in gated_panel_states() {
        assert_controls_disabled(&state, EDIT_CONTROLS);
        for (label, action) in [
            ("Done", MeshEditorAction::Done),
            ("Cancel", MeshEditorAction::Cancel),
        ] {
            let expected = (!state.status.busy).then_some(action);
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
        selection: MeshEditorSelectionState {
            object: true,
            ..Default::default()
        },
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
    super::set_sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove, 0.9);
    assert_eq!(
        sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        0.9
    );
    assert_eq!(
        sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::Smooth),
        SculptToolKind::Smooth.default_strength()
    );
}

#[test]
fn every_group_renders_across_states_without_panicking() {
    let states = [
        MeshEditorPanelState::default(),
        MeshEditorPanelState {
            selected_face_count: 5,
            history: MeshEditorHistoryState {
                undo: true,
                redo: true,
            },
            selection: MeshEditorSelectionState {
                lasso: true,
                object: false,
                through_mesh: true,
            },
            sculpt_armed: None,
            status: MeshEditorStatusState {
                dirty: true,
                busy: false,
                sculpt_pending: false,
            },
            active_tab: EditorTab::Sculpt,
        },
        MeshEditorPanelState {
            selection: MeshEditorSelectionState {
                object: true,
                ..Default::default()
            },
            ..Default::default()
        },
        MeshEditorPanelState {
            sculpt_armed: Some(SculptToolKind::Smooth),
            ..Default::default()
        },
        MeshEditorPanelState {
            status: MeshEditorStatusState {
                busy: true,
                ..Default::default()
            },
            ..Default::default()
        },
    ];
    for state in states {
        let enabled = !state.status.busy && !state.status.sculpt_pending;
        let locale = LocaleManager::for_tests();
        egui::__run_test_ui(|ui| {
            ui.set_width(212.0);
            let _ = tab_strip(ui, &state, &locale);
            let _ = selection(ui, &state, enabled, &locale);
            let _ = selection_commands(ui, &state, enabled, &locale);
            let _ = close_holes(ui, SceneKey::INITIAL, &state, enabled, &locale);
            let _ = sculpt(ui, SceneKey::INITIAL, &state, enabled, &locale);
            status_line(ui, &state, &locale);
            let _ = commit_bar(ui, &state, !state.status.busy, &locale);
        });
    }
}
