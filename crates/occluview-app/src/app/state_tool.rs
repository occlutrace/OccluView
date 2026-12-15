//! Tool-owned state for edit, sculpt, align, cut, bridge-split, measure and the
//! mesh-editor tab. Stale worker results are rejected at the tool boundary.
//! Selection and undo live in `DocumentState`.

use eframe::egui;
use occluview_core::SceneMeshId;

use crate::align::state::AlignState;
use crate::bridge_split::{BridgeSplitController, BridgeSplitMode};
use crate::contact::state::ContactState;
use crate::cut::cut_manipulator::CutManipulator;
use crate::cut::cut_tool::CutTool;
use crate::cut::section_view::SectionView;
use crate::i18n::message_id;
use crate::measure::tool::MeasureTool;
use crate::mesh_editor::overlay::EditorTab;
use crate::sculpt::tool::SculptTool;

use super::SceneContext;

/// Viewport tool about to take pointer ownership.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ViewportTool {
    Edit,
    Align,
    Cut,
    Measure,
}

impl SceneContext<'_> {
    fn editing_blocks_cut_view(&self) -> bool {
        self.document.edit_mode.has_active_session()
            || self.tools.sculpt.armed.is_some()
            || self.align_active()
    }

    /// Make `next` the viewport tool owner and return true, or return false
    /// when an edit or sculpt step is busy, Cut is refused while edit, sculpt
    /// or align state is active, or align cancellation leaves Align armed. On
    /// success, finishes or cancels the previous owner's session and disarms
    /// its tools.
    pub(super) fn prepare_viewport_tool_entry(
        &mut self,
        next: ViewportTool,
        ctx: &egui::Context,
    ) -> bool {
        if self.document.edit_mode.is_busy() || self.tools.sculpt.is_busy() {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(message_id!("repair-edit-busy")),
            );
            ctx.request_repaint();
            return false;
        }
        if next == ViewportTool::Cut && self.editing_blocks_cut_view() {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(message_id!("cut-blocked-by-edit")),
            );
            ctx.request_repaint();
            return false;
        }
        if next != ViewportTool::Edit && self.document.edit_mode.has_active_session() {
            self.finish_mesh_edit_session_now(ctx);
        }
        if next != ViewportTool::Align && self.tools.align.tool.is_armed() {
            if next == ViewportTool::Edit {
                // Editing keeps the current scan poses, like Bridge Split entry.
                self.finish_align_session(ctx);
            } else {
                self.cancel_align_session(ctx);
                if self.tools.align.tool.is_armed() {
                    return false;
                }
            }
        }
        if self.tools.bridge_split_active() {
            let reason = self
                .ui
                .locale
                .tr(message_id!("bridge-canceled"));
            self.cancel_bridge_split(&reason);
        }
        self.abort_sculpt_stroke();
        self.tools.sculpt.disarm();
        if next != ViewportTool::Cut {
            self.tools.cut_view.disable();
        }
        if next != ViewportTool::Measure {
            self.tools.measure.disarm();
        }
        self.document.mesh_selection_drag = None;
        self.render.invalidation.overlay_tools_changed();
        ctx.request_repaint();
        true
    }

    /// Start or retarget the one selection session used by all Edit entries.
    pub(super) fn begin_mesh_edit_session(&mut self, layer_id: SceneMeshId) -> bool {
        let editable = self.document.scene.as_ref().is_some_and(|scene| {
            scene.meshes().iter().any(|entry| {
                entry.id() == layer_id
                    && entry.visible
                    && !entry.mesh.is_point_cloud()
                    && entry.mesh.triangle_count() > 0
            })
        });
        if !editable {
            return false;
        }
        let ctx = self.ui.repaint_ctx.clone();
        if !self.prepare_viewport_tool_entry(ViewportTool::Edit, &ctx) {
            return false;
        }
        // Capture the scene after tool teardown; the edit checkpoint stores it
        // so Cancel restores this document.
        let Some(scene) = self.document.scene.clone() else {
            return false;
        };
        let Some(entry) = scene.meshes().iter().find(|entry| entry.id() == layer_id) else {
            return false;
        };
        let starting = !self.document.edit_mode.has_active_session();
        if starting {
            self.document.capture_edit_metadata();
        }
        if !self.document.edit_mode.begin_face_selection(entry, &scene) {
            if starting {
                self.document.discard_edit_metadata();
            }
            return false;
        }
        self.tools.editor_tab = EditorTab::EditMesh;
        self.render.invalidation.selection_changed();
        true
    }
}

/// Per-scene controllers for the editing tools and the contacts readout.
pub(super) struct ToolState {
    pub(super) cut_view: CutTool,
    /// Bridge Split, separate from Cut View's clipping.
    pub(super) bridge_split: BridgeSplitController,
    pub(super) bridge_split_disc: CutManipulator,
    /// Read-only section panel; the Bridge Split disc owns the pose.
    pub(super) bridge_split_section: SectionView,
    /// Ruler and wall-thickness probe; mutually exclusive with `cut_view`.
    pub(super) measure: MeasureTool,
    pub(super) sculpt: SculptTool,
    pub(super) align: AlignState,
    pub(super) contacts: ContactState,
    pub(super) editor_tab: EditorTab,
}

impl ToolState {
    /// Build idle controllers for a new scene.
    pub(super) fn new() -> Self {
        Self {
            cut_view: CutTool::default(),
            bridge_split: BridgeSplitController::default(),
            bridge_split_disc: CutManipulator::default(),
            bridge_split_section: SectionView::default(),
            measure: MeasureTool::default(),
            sculpt: SculptTool::default(),
            align: AlignState::default(),
            contacts: ContactState::default(),
            editor_tab: EditorTab::default(),
        }
    }

    /// True while a Bridge Split session is active.
    pub(super) fn bridge_split_active(&self) -> bool {
        self.bridge_split.session().mode() != BridgeSplitMode::Off
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_start_idle_with_no_modal_tool_armed() {
        let tools = ToolState::new();

        assert!(!tools.bridge_split_active());
        assert!(tools.sculpt.armed.is_none());
        assert!(!tools.bridge_split_disc.is_active());
        assert!(!tools.cut_view.is_active());
        assert!(!tools.measure.is_active());
        assert!(!tools.align.tool.is_armed());
    }
}
