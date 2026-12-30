//! Tests for mesh editor overlay tabs, selection, sculpt controls and commit bar.

mod narrow_window;
mod sculpt_controls;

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

fn tab_press() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// `theme::window` keeps egui's native title bar, whose drag strip takes keyboard focus and draws
/// no focus of its own (`theme::ring_window_title`); every other tool window rings it, so
/// `overlay::show` must too.
#[test]
fn title_bar_tab_stop_shows_a_focus_ring() {
    use crate::ui::theme::{ThemeTokens, metrics};

    fn frame(
        ctx: &egui::Context,
        state: &MeshEditorPanelState,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let viewport = panel_viewport();
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                focused: true,
                events,
                ..Default::default()
            },
            |ui| {
                // The 3D view is not a Tab stop, so only the floating window takes focus.
                ui.allocate_rect(viewport, egui::Sense::hover());
                let _ = super::show(
                    ui.ctx(),
                    SceneKey::INITIAL,
                    viewport,
                    state.clone(),
                    &LocaleManager::for_tests(),
                );
            },
        )
    }

    let ctx = egui::Context::default();
    let state = MeshEditorPanelState::default();
    let mut title_stops = 0;
    for step in 0..24 {
        let events = if step < 2 {
            Vec::new()
        } else {
            vec![tab_press()]
        };
        let mut output = frame(&ctx, &state, events);
        output.textures_delta.clear();
        let Some(stop) = ctx
            .memory(egui::Memory::focused)
            .and_then(|id| ctx.read_response(id))
        else {
            continue;
        };
        let window = ctx
            .memory(|memory| {
                memory.area_rect(scoped_id("occluview_mesh_editor_window", SceneKey::INITIAL))
            })
            .expect("the mesh editor window was laid out");
        let title_band_end = window.top() + metrics::WINDOW_TITLE_BAND_PX;
        let center = stop.rect.center();
        if center.y >= title_band_end || center.x < window.left() || center.x > window.right() {
            continue;
        }
        title_stops += 1;
        let accent = ThemeTokens::from_context(&ctx).accent();
        let ringed = output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.rect.center().y < title_band_end
                    && rect.stroke.color == accent
                    && (rect.stroke.width - metrics::FOCUS_STROKE_PX).abs() <= 0.01
                    && rect.fill == egui::Color32::TRANSPARENT
            }
            _ => false,
        });
        assert!(
            ringed,
            "the focused title bar stop at {:?} shows no focus ring",
            stop.rect
        );
    }
    assert!(
        title_stops > 0,
        "Tab never reached the window title strip in 24 presses"
    );
}

#[test]
fn window_width_stays_inside_a_tiny_viewport() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(120.0, 200.0));
    let width = super::window_width(viewport);
    assert!(
        width <= viewport.width(),
        "window width {width} exceeds the viewport width {}",
        viewport.width()
    );
}
