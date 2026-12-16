//! Mesh editor tool window: Edit Mesh and Sculpt tabs over a shared status and commit bar.

use eframe::egui;

use crate::app::workspace::id::SceneKey;
use crate::i18n::{LocaleManager, message_id};
use crate::sculpt::tool::SculptToolKind;
use crate::ui::app_chrome::status_overlay_rect;
use crate::ui::theme::{ThemeTokens, metrics, window, window_contents};

use self::settings::scoped_id;
pub(crate) use self::settings::{
    close_holes_limit_mm, sculpt_radius_mm, sculpt_radius_share, sculpt_strength, sculpt_tip,
    set_sculpt_radius_mm, set_sculpt_radius_share, set_sculpt_strength, set_sculpt_tip,
};

mod controls;

mod icon_cell;

mod sculpt_section;

mod sections;

mod session;

mod settings;

/// The two tabs of the editor window; exactly one is shown at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum EditorTab {
    #[default]
    EditMesh,
    Sculpt,
}

/// Command emitted by one click in the panel, at most one per frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MeshEditorAction {
    SwitchTab(EditorTab),
    SelectAll,
    InvertSelection,
    ClearSelection,
    ToggleLasso,
    ToggleObject,
    ToggleThroughMesh,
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

/// Undo and redo availability for the editor panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MeshEditorHistoryState {
    pub(crate) undo: bool,
    pub(crate) redo: bool,
}

/// Selection mode toggles for the editor panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MeshEditorSelectionState {
    pub(crate) lasso: bool,
    pub(crate) object: bool,
    /// Lasso mode: false = surface, true = through-mesh.
    pub(crate) through_mesh: bool,
}

/// Session status flags for the editor panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MeshEditorStatusState {
    pub(crate) dirty: bool,
    pub(crate) busy: bool,
    /// Whether Sculpt has an in-flight drag or worker output; structural operations wait for it.
    pub(crate) sculpt_pending: bool,
}

/// Per-frame snapshot of the editor's controller state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MeshEditorPanelState {
    pub(crate) selected_face_count: usize,
    pub(crate) history: MeshEditorHistoryState,
    pub(crate) selection: MeshEditorSelectionState,
    pub(crate) sculpt_armed: Option<SculptToolKind>,
    pub(crate) status: MeshEditorStatusState,
    pub(crate) active_tab: EditorTab,
}

fn window_width(viewport: egui::Rect) -> f32 {
    let max_width = (viewport.width() - metrics::MESH_EDITOR_WINDOW_VIEWPORT_MARGIN_PX)
        .max(metrics::MESH_EDITOR_WINDOW_MIN_VIEWPORT_WIDTH_PX);
    (viewport.width() * metrics::MESH_EDITOR_WINDOW_WIDTH_RATIO)
        .clamp(
            metrics::MESH_EDITOR_WINDOW_MIN_WIDTH_PX,
            metrics::MESH_EDITOR_WINDOW_MAX_WIDTH_PX,
        )
        .min(max_width)
}

/// The part of the viewport the window may cover: everything above the status strip.
fn window_bounds(viewport: egui::Rect) -> egui::Rect {
    let floor = status_overlay_rect(viewport).top() - metrics::SPACE_MEDIUM_PX;
    egui::Rect::from_min_max(
        viewport.min,
        egui::pos2(viewport.max.x, floor.max(viewport.min.y)),
    )
}

fn default_pos(viewport: egui::Rect) -> egui::Pos2 {
    let width = window_width(viewport);
    let estimated_height = metrics::MESH_EDITOR_ESTIMATED_HEIGHT_PX;
    let max_x = (viewport.max.x - width - metrics::MESH_EDITOR_WINDOW_INSET_PX).max(viewport.min.x);
    let x = (viewport.min.x + metrics::MESH_EDITOR_WINDOW_INSET_PX)
        .min(max_x)
        .max(viewport.min.x);
    let y = (window_bounds(viewport).max.y - estimated_height)
        .max(viewport.min.y + metrics::MESH_EDITOR_WINDOW_INSET_PX);
    egui::pos2(x, y)
}

/// Show the movable mesh editor window; returns the requested action, if any.
pub(crate) fn show(
    ctx: &egui::Context,
    scene_key: SceneKey,
    viewport_rect: egui::Rect,
    state: MeshEditorPanelState,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let width = window_width(viewport_rect);
    let mut action = None;
    window(
        ThemeTokens::from_context(ctx),
        locale.tr(message_id!("meshedit-window-title")),
        width,
    )
    .id(scoped_id("occluview_mesh_editor_window", scene_key))
    .default_pos(default_pos(viewport_rect))
    .constrain_to(window_bounds(viewport_rect))
    .resizable(false)
    .collapsible(false)
    .show(ctx, |ui| {
        ui.set_min_width(width - metrics::MESH_EDITOR_BODY_INSET_PX);
        ui.set_width(width - metrics::MESH_EDITOR_BODY_INSET_PX);
        action = window_contents(ui, viewport_rect.height(), |ui| {
            window_body(ui, scene_key, state, locale)
        });
    });
    action
}

fn window_body(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: MeshEditorPanelState,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    ui.spacing_mut().item_spacing = egui::vec2(metrics::SPACE_MEDIUM_PX, 3.0);
    // Hover and press transitions are shorter than the egui default.
    ui.style_mut().animation_time = 0.05;
    // Structural operations wait for a running write; Done and Cancel depend only on `busy`.
    let ops_enabled = !state.status.busy && !state.status.sculpt_pending;

    // The first emitted action wins.
    let mut action = sections::tab_strip(ui, &state, locale);
    ui.add_space(metrics::SPACE_SMALL_PX);
    match state.active_tab {
        EditorTab::EditMesh => {
            action = action.or(sections::selection(ui, &state, ops_enabled, locale));
            action = action.or(sections::selection_commands(
                ui,
                &state,
                ops_enabled,
                locale,
            ));
            action = action.or(sections::close_holes(
                ui,
                scene_key,
                &state,
                ops_enabled,
                locale,
            ));
        }
        EditorTab::Sculpt => {
            action = action.or(sculpt_section::sculpt(
                ui,
                scene_key,
                &state,
                ops_enabled,
                locale,
            ));
        }
    }
    session::status_line(ui, &state, locale);
    action = action.or(session::commit_bar(ui, &state, !state.status.busy, locale));
    action
}

#[cfg(test)]
mod tests;
