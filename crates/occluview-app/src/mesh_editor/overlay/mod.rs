//! Mesh editor tool window: Edit Mesh and Sculpt tabs over a shared status and
//! commit bar. Buttons map to a [`MeshEditorAction`] that `app::mesh_edit`
//! applies; tool sections render in `sections`, the bars in `session`.

use eframe::egui;

use crate::app::workspace::id::SceneKey;

use crate::sculpt::tool::SculptToolKind;

use super::settings::{close_holes_limit_value_id, scoped_id, sculpt_strength_id};
pub(crate) use super::settings::{
    close_holes_limit_mm, sculpt_radius_mm, sculpt_radius_share, sculpt_strength, sculpt_tip,
    set_sculpt_radius_mm, set_sculpt_radius_share, set_sculpt_strength, set_sculpt_tip,
};
pub(in crate::mesh_editor) use super::settings::{
    close_holes_limit_enabled, close_holes_limit_value_mm, set_close_holes_limit_enabled,
    set_close_holes_limit_mm, CLOSE_HOLES_LIMIT_DEFAULT_MM, CLOSE_HOLES_LIMIT_MAX_MM,
    CLOSE_HOLES_LIMIT_MIN_MM,
};

mod controls;
mod icon_cell;
mod sections;
mod session;

/// The two tabs of the editor window; exactly one is shown at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum EditorTab {
    #[default]
    EditMesh,
    Sculpt,
}

/// Command emitted by one click in the panel; the window emits at most one per
/// frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MeshEditorAction {
    SwitchTab(EditorTab),
    SelectAll,
    InvertSelection,
    ClearSelection,
    ToggleLasso,
    ToggleObject,
    ToggleThroughMesh,
    /// Arm/disarm one interactive sculpt tool.
    ToggleSculpt(SculptToolKind),
    Done,
    Cancel,
    Delete,
    Crop,
    Cut,
    Separate,
    CloseHoles,
    Undo,
    Redo,
}

/// Per-frame snapshot of the editor's controller state. The window only reads
/// it and returns the action, if any.
#[expect(clippy::struct_excessive_bools, reason = "independent per-frame UI gates")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MeshEditorPanelState {
    pub(crate) selected_face_count: usize,
    pub(crate) can_undo: bool,
    pub(crate) can_redo: bool,
    pub(crate) lasso_armed: bool,
    pub(crate) object_mode: bool,
    /// Lasso mode: false = surface, true = through-mesh.
    pub(crate) through_mesh: bool,
    pub(crate) sculpt_armed: Option<SculptToolKind>,
    /// Whether the session has uncommitted edits.
    pub(crate) dirty: bool,
    /// Whether a mesh operation is running.
    pub(crate) busy: bool,
    /// Whether Sculpt has an in-flight drag or worker output; structural
    /// operations wait for it.
    pub(crate) sculpt_pending: bool,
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

/// The part of the viewport the window may cover: everything above the status strip.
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

fn window_body(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: MeshEditorPanelState,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 3.0);
    // Snappier hover/press for this dense tool palette than the global chrome.
    ui.style_mut().animation_time = 0.05;
    // Structural operations wait for a running write; Done and Cancel depend only on `busy`.
    let ops_enabled = !state.busy && !state.sculpt_pending;

    // Every section renders each frame; the first emitted action wins.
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
mod tests;
