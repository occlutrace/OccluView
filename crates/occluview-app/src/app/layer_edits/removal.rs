//! Removal of a layer that holds work not saved to disk: the request waits for the operator.

use eframe::egui;
use occluview_core::SceneMeshId;

use crate::app::SceneContext;
use crate::app::guard_dialog::{GuardDialogAction, GuardDialogSpec, show_guard_dialog};
use crate::app::state_ui::PendingLayerRemoval;
use crate::i18n::message_id;
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use crate::layers_overlay::{self, LayerOverlayChanges};

impl SceneContext<'_> {
    /// Park the removal of `layer_id` behind the unsaved-work guard when it would discard
    /// unsaved edits, a live sculpt stroke, or an open Align drag; true when parked.
    pub(super) fn park_removal_of_unsaved_layer(&mut self, layer_id: SceneMeshId) -> bool {
        let live_stroke = self.document.unsaved_sculpt_stroke
            && self.document.edit_mode.session_layer_id() == Some(layer_id);
        let open_drag = self.document.unsaved_drag_pose
            && self
                .tools
                .align
                .drag
                .as_ref()
                .is_some_and(|drag| drag.layer == layer_id);
        let unsaved =
            live_stroke || open_drag || self.document.unsaved_edit_layer_ids.contains(&layer_id);
        if unsaved {
            self.ui.pending_layer_removal = Some(PendingLayerRemoval {
                scene_key: self.scene_key,
                layer_id,
            });
        }
        unsaved
    }

    /// Draw the guard of a parked removal and dispatch its answer.
    pub(in crate::app) fn guard_pending_layer_removal(
        &mut self,
        layer_id: SceneMeshId,
        ctx: &egui::Context,
    ) {
        // The close and replace guards take precedence; the parked removal waits.
        if self.ui.close_guard_open || self.ui.pending_replace_open.is_some() {
            return;
        }
        let Some(label) = self.live_layer_label(layer_id) else {
            self.ui.pending_layer_removal = None;
            return;
        };
        let locale = &self.ui.locale;
        let busy_note = (self.document.edit_mode.is_busy() || self.sculpt_has_live_work())
            .then(|| locale.tr(message_id!("edit-session-busy")));
        let response = show_guard_dialog(
            ctx,
            locale,
            GuardDialogSpec {
                id: "layer-removal-guard",
                title: &locale.tr(message_id!("workspace-close-title")),
                headline: &locale
                    .tr_with(message_id!("guard-remove-headline"), &[("layer", &label)]),
                note: busy_note.as_deref(),
                detail: &locale.tr(message_id!("guard-remove-detail")),
                destructive_label: &locale.tr(message_id!("guard-remove-destructive")),
            },
        );
        match response.action {
            Some(GuardDialogAction::Save) => {
                if !self.refuse_busy_guard_action() && self.save_layer_before_removal(layer_id) {
                    self.finish_layer_removal(layer_id, ctx);
                }
            }
            Some(GuardDialogAction::Destructive) => {
                if !self.refuse_busy_guard_action() {
                    self.finish_layer_removal(layer_id, ctx);
                }
            }
            Some(GuardDialogAction::Cancel) => self.ui.pending_layer_removal = None,
            None => {}
        }
    }

    fn live_layer_label(&self, layer_id: SceneMeshId) -> Option<String> {
        let scene = self.document.scene.as_ref()?;
        let index = scene
            .meshes()
            .iter()
            .position(|entry| entry.id() == layer_id)?;
        Some(layers_overlay::layer_label(
            &self.document.current_paths,
            &scene.meshes()[index],
            index,
            &self.ui.locale,
        ))
    }

    fn live_layer_request(
        &self,
        layer_id: SceneMeshId,
        action: LayerContextAction,
    ) -> Option<LayerContextRequest> {
        let index = self
            .document
            .scene
            .as_ref()?
            .meshes()
            .iter()
            .position(|entry| entry.id() == layer_id)?;
        Some(LayerContextRequest {
            index,
            layer_id,
            action,
        })
    }

    /// Export the layer through its dialog; false when canceled or failed.
    fn save_layer_before_removal(&mut self, layer_id: SceneMeshId) -> bool {
        let request = self.live_layer_request(layer_id, LayerContextAction::ExportLayer);
        let (Some(scene), Some(request)) = (self.document.scene.clone(), request) else {
            return false;
        };
        let paths = self.document.current_paths.clone();
        self.save_layer_export_dialog(scene.as_ref(), &paths, request)
    }

    /// Remove the layer the guard was asked about; its edits are saved or given up.
    fn finish_layer_removal(&mut self, layer_id: SceneMeshId, ctx: &egui::Context) {
        self.ui.pending_layer_removal = None;
        self.document.forget_unsaved_edits(&[layer_id]);
        let request = self.live_layer_request(layer_id, LayerContextAction::Remove);
        let (Some(scene), Some(request)) = (self.document.scene.clone(), request) else {
            return;
        };
        let paths = self.document.current_paths.clone();
        let changes = LayerOverlayChanges {
            context_request: Some(request),
            ..LayerOverlayChanges::default()
        };
        self.apply_layer_edits_to_scene(scene, &paths, changes, ctx);
    }
}
