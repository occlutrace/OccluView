//! Operator confirmation of ambiguous source units, recorded as one undo step.

use occluview_core::{Scene, SceneMeshId, SourceUnit, UnitConfidence};

use crate::app::SceneContext;
use crate::app::state_document::DocumentState;
use crate::edit_mode::EditModeCommand;
use crate::i18n::message_id;
use crate::layer_actions::{LayerContextAction, LayerContextApply, LayerContextRequest};

use super::{refuse_busy_layer_edit, structural_apply, with_undoable_note};

impl SceneContext<'_> {
    /// Confirm source units for every layer sharing the clicked layer's source.
    pub(super) fn confirm_layer_units(
        &mut self,
        scene: &mut Scene,
        request: LayerContextRequest,
    ) -> LayerContextApply {
        let interpretation = match request.action {
            LayerContextAction::ConfirmMillimeters => SourceUnit::Millimeters,
            LayerContextAction::ConfirmMeters => SourceUnit::Meters,
            _ => return LayerContextApply::default(),
        };
        let Some(layer) = scene.meshes().get(request.index) else {
            return LayerContextApply::default();
        };
        if layer.id() != request.layer_id
            || layer.import_units().confidence != UnitConfidence::Ambiguous
        {
            return LayerContextApply::default();
        }
        let source = layer.export_source_layer_id();
        // Open edit, sculpt, or armed Align state blocks the unit step.
        if self.document.edit_mode.has_active_session()
            || self.tools.sculpt.is_busy()
            || self.align_active()
        {
            return refuse_busy_layer_edit(self.scene_ui, &self.ui.locale);
        }
        if !confirm_source_units(
            self.document,
            scene,
            source,
            request.layer_id,
            interpretation,
        ) {
            return LayerContextApply::default();
        }
        let status = self.ui.locale.tr(message_id!("layer-units-confirmed"));
        self.scene_ui.status_message = Some(with_undoable_note(
            &self.document.edit_mode,
            &self.ui.locale,
            status,
        ));
        structural_apply()
    }
}

/// Applies one source's unit decision as a single history step; false on failure.
fn confirm_source_units(
    document: &mut DocumentState,
    scene: &mut Scene,
    source_layer_id: SceneMeshId,
    clicked_layer_id: SceneMeshId,
    interpretation: SourceUnit,
) -> bool {
    // One import interpretation per split: plan every piece before taking history.
    let Some(desired_scale) = interpretation.millimeters_per_unit() else {
        return false;
    };
    let mut updates = Vec::new();
    for (index, entry) in scene.meshes().iter().enumerate() {
        if entry.export_source_layer_id() != source_layer_id {
            continue;
        }
        let units = entry.import_units();
        if units.confidence == UnitConfidence::ConfirmedByOperator
            && units.scale_to_mm.to_bits() == desired_scale.to_bits()
        {
            continue;
        }
        if !matches!(
            units.confidence,
            UnitConfidence::Ambiguous | UnitConfidence::ConfirmedByOperator
        ) {
            continue;
        }
        let mut confirmed = entry.clone();
        if !confirmed.confirm_import_units(interpretation) {
            return false;
        }
        updates.push((index, confirmed));
    }
    let Some(token) =
        document
            .edit_mode
            .begin_scene_edit(scene, clicked_layer_id, EditModeCommand::MoveLayer)
    else {
        return false;
    };
    for (index, updated) in updates {
        document.mark_mesh_edits_unsaved(updated.id());
        scene.meshes_mut()[index] = updated;
    }
    let finish = document.edit_mode.finish_scene_edit_success(token, scene);
    if finish != crate::edit_mode::BusyFinish::Applied {
        tracing::warn!(?finish, "unit confirmation finish did not apply");
    }
    true
}

#[cfg(test)]
mod tests;
