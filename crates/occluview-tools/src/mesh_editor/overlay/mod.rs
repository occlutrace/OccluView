//! Mesh editor tool window: Edit Mesh and Sculpt tabs over a shared status and commit bar.

use eframe::egui;

use crate::i18n::{LocaleManager, message_id};
use crate::ids::SceneKey;
use crate::sculpt::tool::SculptToolKind;
use crate::ui::status_row::status_overlay_rect;
use crate::ui::theme::{ThemeTokens, metrics, ring_window_title, window, window_contents};

use self::settings::scoped_id;
pub use self::settings::{
    close_holes_limit_mm, sculpt_radius_mm, sculpt_radius_share, sculpt_strength, sculpt_tip,
    set_sculpt_radius_mm, set_sculpt_radius_share, set_sculpt_strength, set_sculpt_tip,
};

mod controls;

mod icon_cell;

mod sculpt_section;

mod sections;

mod session;

mod settings;

/// Hover and press transition time for the editor window, in seconds.
const WINDOW_ANIMATION_S: f32 = 0.05;

/// The two tabs of the editor window; exactly one is shown at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EditorTab {
    #[default]
    /// Selection and structural editing tools.
    EditMesh,
    /// Freeform sculpting tools.
    Sculpt,
}

/// Command emitted by one click in the panel, at most one per frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshEditorAction {
    /// Activate the given tab.
    SwitchTab(EditorTab),
    /// Select every face.
    SelectAll,
    /// Invert the current face selection.
    InvertSelection,
    /// Clear the face selection.
    ClearSelection,
    /// Toggle lasso selection mode.
    ToggleLasso,
    /// Toggle whole-object selection mode.
    ToggleObject,
    /// Toggle through-mesh lasso selection.
    ToggleThroughMesh,
    /// Arm or disarm the given sculpt tool.
    ToggleSculpt(SculptToolKind),
    /// Commit pending edits and close the window.
    Done,
    /// Discard pending edits and close the window.
    Cancel,
    /// Delete the selected faces.
    Delete,
    /// Keep only the selected faces.
    Crop,
    /// Cut the mesh along the current cut.
    Cut,
    /// Move the selection into a separate layer.
    Separate,
    /// Close holes within the configured size limit.
    CloseHoles,
    /// Undo the last edit.
    Undo,
    /// Redo the last undone edit.
    Redo,
}

/// Undo and redo availability for the editor panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshEditorHistoryState {
    /// Whether undo is available.
    pub undo: bool,
    /// Whether redo is available.
    pub redo: bool,
}

/// Selection mode toggles for the editor panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshEditorSelectionState {
    /// Whether lasso selection mode is active.
    pub lasso: bool,
    /// Whether whole-object selection mode is active.
    pub object: bool,
    /// Lasso mode: false = surface, true = through-mesh.
    pub through_mesh: bool,
}

/// Session status flags for the editor panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshEditorStatusState {
    /// Whether the working mesh differs from the committed scene.
    pub dirty: bool,
    /// Whether a structural operation is running.
    pub busy: bool,
    /// Whether Sculpt has an in-flight drag or worker output; structural operations wait for it.
    pub sculpt_pending: bool,
}

/// Per-frame snapshot of the editor's controller state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshEditorPanelState {
    /// Number of currently selected faces.
    pub selected_face_count: usize,
    /// Undo and redo availability.
    pub history: MeshEditorHistoryState,
    /// Selection mode toggles.
    pub selection: MeshEditorSelectionState,
    /// Sculpt tool currently armed, if any.
    pub sculpt_armed: Option<SculptToolKind>,
    /// Session status flags.
    pub status: MeshEditorStatusState,
    /// Tab currently shown.
    pub active_tab: EditorTab,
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
    let floor = status_overlay_rect(viewport).top() - metrics::SPACE_S;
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
pub fn show(
    ctx: &egui::Context,
    scene_key: SceneKey,
    viewport_rect: egui::Rect,
    state: MeshEditorPanelState,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let width = window_width(viewport_rect);
    let mut action = None;
    let shown = window(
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
    if let Some(shown) = shown {
        ring_window_title(ctx, &shown.response);
    }
    action
}

fn window_body(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: MeshEditorPanelState,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    ui.spacing_mut().item_spacing = egui::vec2(metrics::SPACE_S, metrics::SPACE_2XS);
    // Hover and press transitions are shorter than the egui default.
    ui.style_mut().animation_time = WINDOW_ANIMATION_S;
    // Structural operations wait for a running write; Done and Cancel depend only on `busy`.
    let ops_enabled = !state.status.busy && !state.status.sculpt_pending;

    // The first emitted action wins.
    let mut action = sections::tab_strip(ui, &state, locale);
    ui.add_space(metrics::SPACE_XS);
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
