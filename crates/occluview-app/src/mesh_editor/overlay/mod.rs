//! Mesh editor tool window: Edit Mesh and Sculpt tabs over a shared status
//! and commit bar. Buttons map to a [`MeshEditorAction`] the viewport applies;
//! sliders, tip pickers and the hole limit store per-scene settings. Tool
//! sections render in `sections`, the bars in `session`.

use eframe::egui;

use crate::app::workspace::id::SceneKey;

use crate::sculpt::sculpt_tool::SculptToolKind;

use super::settings::{close_holes_limit_id, scoped_id, sculpt_strength_id};
pub(crate) use super::settings::{
    close_holes_limit_enabled, close_holes_limit_mm, sculpt_radius_mm, sculpt_radius_share,
    sculpt_strength, sculpt_tip, set_close_holes_limit_enabled, set_sculpt_radius_mm,
    set_sculpt_radius_share, set_sculpt_strength, set_sculpt_tip, CLOSE_HOLES_LIMIT_DEFAULT_MM,
    CLOSE_HOLES_LIMIT_MAX_MM, CLOSE_HOLES_LIMIT_MIN_MM,
};

mod sections;
mod session;

/// The two tabs of the editor window: selection/repair tools, or the sculpt
/// brushes. Exactly one is shown at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum EditorTab {
    #[default]
    EditMesh,
    Sculpt,
}

/// Actions the mesh editor window can request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MeshEditorAction {
    /// Switch the active tab.
    SwitchTab(EditorTab),
    SelectAll,
    InvertSelection,
    ClearSelection,
    /// Arm/disarm the freehand lasso capture (the dental CAD "Edit Mesh" lasso).
    ToggleLasso,
    /// Arm/disarm Object pick: click one whole object of a multi-object STL.
    ToggleObject,
    /// Switch between surface (front-facing) and through-mesh selection.
    ToggleThroughMesh,
    /// Arm/disarm one interactive sculpt tool (the dental CAD Freeforming
    /// workflow: the Add/Remove clay knife or the Smooth relaxer), dragged on
    /// the surface.
    ToggleSculpt(SculptToolKind),
    /// Confirm the edit session: keep edits, close the window.
    Done,
    /// Revert the whole edit session to the captured baseline.
    Cancel,
    Delete,
    Crop,
    Cut,
    Separate,
    CloseHoles,
    Undo,
    Redo,
}

/// State the window renders from. Each bool is an independent flag (tool mode
/// or session phase), not a bitfield of one concept.
#[expect(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MeshEditorPanelState {
    /// Total selected faces across visible editable layers.
    pub(crate) selected_face_count: usize,
    /// Whether an edit operation can be undone right now.
    pub(crate) can_undo: bool,
    /// Whether an undone edit operation can be re-applied right now.
    pub(crate) can_redo: bool,
    /// Whether the freehand lasso owns the primary viewport drag.
    pub(crate) lasso_armed: bool,
    /// Whether Object pick is armed (a click selects a whole component).
    pub(crate) object_mode: bool,
    /// Lasso mode: false = surface/front-facing, true = through-mesh.
    pub(crate) through_mesh: bool,
    /// The armed sculpt tool, if any (owns the primary drag when set).
    pub(crate) sculpt_armed: Option<SculptToolKind>,
    /// Whether the session carries uncommitted edits (Done is meaningful).
    pub(crate) dirty: bool,
    /// Whether a mesh operation is running (all mutating buttons disabled).
    pub(crate) busy: bool,
    /// Whether Sculpt has an in-flight drag or worker output. Structural mesh
    /// operations must wait for it, while Done/Cancel remain available.
    pub(crate) sculpt_pending: bool,
    /// Which tab is showing.
    pub(crate) active_tab: EditorTab,
}

const WINDOW_WIDTH_MIN: f32 = 200.0;
const WINDOW_WIDTH_MAX: f32 = 320.0;

fn window_width(viewport: egui::Rect) -> f32 {
    let max_width = (viewport.width() - 28.0).max(180.0);
    (viewport.width() * 0.22)
        .clamp(WINDOW_WIDTH_MIN, WINDOW_WIDTH_MAX)
        .min(max_width)
}

/// The part of the viewport the window may cover: everything above the status
/// strip, which reports why a button refused a click.
fn window_bounds(viewport: egui::Rect) -> egui::Rect {
    let floor = crate::ui::app_chrome::status_overlay_rect(viewport).top() - 6.0;
    egui::Rect::from_min_max(
        viewport.min,
        egui::pos2(viewport.max.x, floor.max(viewport.min.y)),
    )
}

fn default_pos(viewport: egui::Rect) -> egui::Pos2 {
    let width = window_width(viewport);
    let estimated_height = 380.0;
    let x = viewport.min.x + 16.0;
    let y = (window_bounds(viewport).max.y - estimated_height).max(viewport.min.y + 16.0);
    egui::pos2(x.min(viewport.max.x - width - 16.0), y)
}

/// Show the movable mesh editor window; returns the requested action, if any.
pub(crate) fn show(
    ctx: &egui::Context,
    scene_key: SceneKey,
    viewport_rect: egui::Rect,
    state: MeshEditorPanelState,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    let width = window_width(viewport_rect);
    let mut action = None;
    crate::ui::ui_theme::window(
        crate::ui::ui_theme::ThemeTokens::from_context(ctx),
        locale.text(crate::i18n::message_id!("meshedit-window-title")),
        width,
    )
    .id(scoped_id("occluview_mesh_editor_window", scene_key))
    .default_pos(default_pos(viewport_rect))
    .constrain_to(window_bounds(viewport_rect))
    .resizable(false)
    .collapsible(false)
    .show(ctx, |ui| {
        ui.set_min_width(width - 24.0);
        ui.set_width(width - 24.0);
        action = crate::ui::ui_theme::window_contents(ui, viewport_rect.height(), |ui| {
            window_body(ui, scene_key, state, locale)
        });
    });
    action
}

/// Window body: tab strip, active tab tools, then the shared status and commit bar.
fn window_body(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: MeshEditorPanelState,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 3.0);
    // Snappier hover/press for this dense tool palette than the global chrome.
    ui.style_mut().animation_time = 0.05;
    // Structural operations are disabled while a mesh operation or a sculpt
    // write runs; Done and Cancel depend only on `busy`.
    let ops_enabled = !state.busy && !state.sculpt_pending;

    let mut action = sections::tab_strip(ui, &state, locale);
    ui.add_space(4.0);
    match state.active_tab {
        EditorTab::EditMesh => {
            action = action.or(sections::selection(ui, &state, ops_enabled, locale));
            action = action.or(sections::selection_commands(ui, &state, ops_enabled, locale));
            action = action.or(sections::close_holes(
                ui,
                scene_key,
                &state,
                ops_enabled,
                locale,
            ));
        }
        EditorTab::Sculpt => {
            action = action.or(sections::sculpt(ui, scene_key, &state, ops_enabled, locale));
        }
    }
    session::status_line(ui, &state, locale);
    action = action.or(session::commit_bar(ui, &state, !state.busy, locale));
    action
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::{
        close_holes_limit_id, close_holes_limit_mm, scoped_id, sculpt_radius_mm, sculpt_strength,
        sculpt_tip, set_close_holes_limit_enabled, set_sculpt_radius_mm, set_sculpt_strength,
        set_sculpt_tip, CLOSE_HOLES_LIMIT_DEFAULT_MM,
    };
    use crate::app::workspace::id::SceneKey;
    use crate::sculpt::sculpt_tool::{SculptTip, SculptToolKind};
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

    /// The window must open above the status row that reports its refusals.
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
        use super::{EditorTab, MeshEditorAction, MeshEditorPanelState};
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
        use super::{MeshEditorAction, MeshEditorPanelState};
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
        use super::{EditorTab, MeshEditorAction, MeshEditorPanelState};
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
        ctx.data_mut(|data| data.insert_temp(close_holes_limit_id(first), 21.0_f32));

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
}
