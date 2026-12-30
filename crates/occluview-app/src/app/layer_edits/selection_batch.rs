//! One selection action applied to every layer with a visible face selection as
//! a single undo step; a refused or failed plan leaves the scene unchanged.

use glam::Mat3;
use occluview_core::{CoreError, Mesh, Scene, SceneMesh, SceneMeshId};
use occluview_formats::scene_import_memory_budget_bytes;
use occluview_mesh_edit::{FaceSelection, MeshEditReport, selected_connected_components_in_mesh};

use crate::app::layer_export::has_unconfirmed_units;
use crate::edit_mode::{EditModeCommand, EditModeController, EditSessionToken};
use crate::layer_actions::{
    LayerContextAction, LayerContextApply, clone_layer_with_mesh, next_layer_tint,
};

use super::cut_separate::{
    MAX_SEPARATE_COMPONENTS, cut_selection_meshes, split_selection_into_meshes,
};
use super::selection_ops::run_face_edit;
use super::structural_apply;
use super::whole_mesh::{
    close_holes_changes_content, close_holes_in_mesh, edit_command_for_layer_action,
};

/// Outcome of one selection batch: the change flags, optional refusal, Close Holes
/// reports, source layers edited in place, and removed layer count.
#[derive(Debug)]
pub(crate) struct SelectionBatchOutcome {
    /// Scene-change flags reported for this batch.
    pub(crate) apply: LayerContextApply,
    /// First refusal reason when the batch changed nothing.
    pub(super) refusal: Option<SelectionBatchRefusal>,
    /// Close Holes report per targeted layer.
    pub(super) holes: Vec<(SceneMeshId, MeshEditReport)>,
    /// Source layers whose mesh changed in place and that are still in the scene;
    /// layers spawned by Cut or Separate are not listed.
    pub(in crate::app) changed_layers: Vec<SceneMeshId>,
    /// Number of layers removed by the plan.
    pub(super) removed_layers: usize,
}

/// Reason a visible selection batch was refused without changing the scene.
#[derive(Debug)]
pub(super) enum SelectionBatchRefusal {
    NoSelection,
    StaleSelection,
    WholeSelection(SceneMeshId),
    TooManyComponents(SceneMeshId, usize),
    TextureBudget(SceneMeshId, usize),
    HistoryBudget,
    Busy,
    /// Close Holes on a layer whose size is still a guess.
    UnconfirmedUnits(SceneMeshId),
}

impl SelectionBatchOutcome {
    fn refused(reason: SelectionBatchRefusal) -> Self {
        Self {
            apply: LayerContextApply::default(),
            refusal: Some(reason),
            holes: Vec::new(),
            changed_layers: Vec::new(),
            removed_layers: 0,
        }
    }

    fn completed(
        apply: LayerContextApply,
        holes: Vec<(SceneMeshId, MeshEditReport)>,
        changed_layers: Vec<SceneMeshId>,
    ) -> Self {
        Self {
            apply,
            refusal: None,
            holes,
            changed_layers,
            removed_layers: 0,
        }
    }
}

enum PlannedEdit {
    Replace {
        layer_id: SceneMeshId,
        mesh: Mesh,
    },
    /// Every face was marked for deletion, so the layer goes.
    Remove {
        layer_id: SceneMeshId,
    },
    Cut {
        layer_id: SceneMeshId,
        remainder: Mesh,
        extracted: Mesh,
    },
    Separate {
        layer_id: SceneMeshId,
        remainder: Mesh,
        components: Vec<Mesh>,
    },
}

impl PlannedEdit {
    fn layer_id(&self) -> SceneMeshId {
        match self {
            Self::Replace { layer_id, .. }
            | Self::Remove { layer_id }
            | Self::Cut { layer_id, .. }
            | Self::Separate { layer_id, .. } => *layer_id,
        }
    }

    fn keeps_layer(&self) -> bool {
        !matches!(self, Self::Remove { .. })
    }
}

/// Apply one selection action to every visible selected layer with no rim limit; test wrapper.
#[cfg(test)]
pub(in crate::app) fn apply_visible_selected_face_mesh_edit_action_for_test(
    scene: &mut Scene,
    edit_mode: &mut EditModeController,
    action: LayerContextAction,
) -> Result<SelectionBatchOutcome, CoreError> {
    apply_visible_selected_face_mesh_edit_action_with_limit(scene, edit_mode, action, None)
}

/// Apply one selection operation to every visible, selected layer, all or nothing.
/// `close_holes_limit_mm` caps the rim perimeter only for `CloseHoles`.
pub(crate) fn apply_visible_selected_face_mesh_edit_action_with_limit(
    scene: &mut Scene,
    edit_mode: &mut EditModeController,
    action: LayerContextAction,
    close_holes_limit_mm: Option<f32>,
) -> Result<SelectionBatchOutcome, CoreError> {
    if edit_mode.is_busy() {
        return Ok(SelectionBatchOutcome::refused(SelectionBatchRefusal::Busy));
    }
    if action == LayerContextAction::CloseHoles {
        return apply_visible_close_holes(scene, edit_mode, close_holes_limit_mm);
    }
    let Some(command) = edit_command_for_layer_action(action) else {
        return Ok(SelectionBatchOutcome::refused(
            SelectionBatchRefusal::StaleSelection,
        ));
    };
    if !action.acts_on_selection() {
        return Ok(SelectionBatchOutcome::refused(
            SelectionBatchRefusal::StaleSelection,
        ));
    }

    let plan = edit_mode.visible_selection_plan(scene);
    let Some(focus_layer_id) = plan.first().map(|selection| selection.layer_id) else {
        return Ok(SelectionBatchOutcome::refused(
            SelectionBatchRefusal::NoSelection,
        ));
    };
    let mut texture_headroom =
        scene_import_memory_budget_bytes().saturating_sub(scene.estimated_memory_bytes());
    let mut planned = Vec::with_capacity(plan.len());
    for selection in &plan {
        let Some(source) = scene.meshes().iter().find(|entry| {
            entry.id() == selection.layer_id
                && entry.visible
                && entry.mesh.topology_id() == selection.topology_id
                && entry.mesh.triangle_count() == selection.selection.len()
        }) else {
            return Ok(SelectionBatchOutcome::refused(
                SelectionBatchRefusal::StaleSelection,
            ));
        };
        match plan_layer_edit(source, &selection.selection, action, &mut texture_headroom)? {
            Ok(edit) => planned.push(edit),
            Err(refusal) => return Ok(SelectionBatchOutcome::refused(refusal)),
        }
    }

    // Refuse a plan that removes every layer: Layer > Remove is the action for that.
    let removed = planned.iter().filter(|edit| !edit.keeps_layer()).count();
    if removed == scene.meshes().len() {
        return Ok(SelectionBatchOutcome::refused(
            SelectionBatchRefusal::WholeSelection(focus_layer_id),
        ));
    }

    Ok(commit_selection_plan(
        scene,
        edit_mode,
        focus_layer_id,
        command,
        planned,
    ))
}

fn plan_layer_edit(
    source: &SceneMesh,
    selection: &FaceSelection,
    action: LayerContextAction,
    texture_headroom: &mut u64,
) -> Result<Result<PlannedEdit, SelectionBatchRefusal>, CoreError> {
    let layer_id = source.id();
    if selection.selected_count() == 0 {
        return Ok(Err(SelectionBatchRefusal::NoSelection));
    }
    if selection.selected_count() == source.mesh.triangle_count() {
        // Delete removes the layer; other actions refuse a whole mesh.
        return Ok(if action == LayerContextAction::DeleteSelectedFaces {
            Ok(PlannedEdit::Remove { layer_id })
        } else {
            Err(SelectionBatchRefusal::WholeSelection(layer_id))
        });
    }
    Ok(Ok(match action {
        LayerContextAction::DeleteSelectedFaces | LayerContextAction::CropToSelectedFaces => {
            PlannedEdit::Replace {
                layer_id,
                mesh: run_face_edit(&source.mesh, selection, action)?.mesh,
            }
        }
        LayerContextAction::CutSelectionToNewLayer => {
            let (remainder, extracted) = cut_selection_meshes(source, selection)?;
            PlannedEdit::Cut {
                layer_id,
                remainder,
                extracted,
            }
        }
        LayerContextAction::SeparateSelectedComponents => {
            let components = selected_connected_components_in_mesh(&source.mesh, selection)?;
            if components.len() > MAX_SEPARATE_COMPONENTS {
                return Ok(Err(SelectionBatchRefusal::TooManyComponents(
                    layer_id,
                    components.len(),
                )));
            }
            // Scene estimates count each texture twice (CPU and GPU); each component adds one.
            // Parts of a layer without UVs drop the texture.
            let texture = source.mesh.texture().filter(|_| source.mesh.has_uvs());
            let copy_bytes = texture.map_or(0, |texture| {
                u64::try_from(texture.rgba().len())
                    .unwrap_or(u64::MAX)
                    .saturating_mul(2)
            });
            let split_bytes =
                copy_bytes.saturating_mul(u64::try_from(components.len()).unwrap_or(u64::MAX));
            if split_bytes > *texture_headroom {
                return Ok(Err(SelectionBatchRefusal::TextureBudget(
                    layer_id,
                    components.len(),
                )));
            }
            *texture_headroom -= split_bytes;
            let split = split_selection_into_meshes(&source.mesh, &components)?;
            PlannedEdit::Separate {
                layer_id,
                remainder: split.remainder,
                components: split.components,
            }
        }
        _ => return Ok(Err(SelectionBatchRefusal::StaleSelection)),
    }))
}

fn refuse_history_budget(
    edit_mode: &mut EditModeController,
    token: EditSessionToken,
) -> SelectionBatchRefusal {
    let finish = edit_mode.finish_edit_noop(token);
    if finish != crate::edit_mode::BusyFinish::Applied {
        tracing::warn!(?finish, "selection batch budget noop finish did not apply");
    }
    SelectionBatchRefusal::HistoryBudget
}

fn refuse_stale_plan(
    edit_mode: &mut EditModeController,
    token: EditSessionToken,
) -> SelectionBatchRefusal {
    let finish = edit_mode.finish_edit_noop(token);
    if finish != crate::edit_mode::BusyFinish::Applied {
        tracing::warn!(?finish, "selection batch stale noop finish did not apply");
    }
    SelectionBatchRefusal::StaleSelection
}

fn commit_planned_edits(
    scene: &mut Scene,
    edit_mode: &mut EditModeController,
    focus_layer_id: SceneMeshId,
    command: EditModeCommand,
    planned: Vec<PlannedEdit>,
) -> Result<(), SelectionBatchRefusal> {
    let Some(token) = edit_mode.begin_scene_edit(scene, focus_layer_id, command) else {
        return Err(SelectionBatchRefusal::Busy);
    };
    if !edit_mode.last_edit_undoable() || !edit_mode.pending_snapshot_fits_budget() {
        return Err(refuse_history_budget(edit_mode, token));
    }

    let mut draft = scene.clone();
    for edit in planned {
        if !apply_planned_edit(&mut draft, edit) {
            // Stale-plan mismatch; the caller's scene is untouched.
            return Err(refuse_stale_plan(edit_mode, token));
        }
    }

    let finish = edit_mode.finish_scene_edit_success(token, &draft);
    if finish != crate::edit_mode::BusyFinish::Applied {
        tracing::warn!(?finish, "selection batch success finish did not apply");
    }
    *scene = draft;
    Ok(())
}

fn commit_selection_plan(
    scene: &mut Scene,
    edit_mode: &mut EditModeController,
    focus_layer_id: SceneMeshId,
    command: EditModeCommand,
    planned: Vec<PlannedEdit>,
) -> SelectionBatchOutcome {
    // A plan that removes its focus records the step under a surviving layer.
    let stays = |id: SceneMeshId| {
        planned
            .iter()
            .all(|edit| edit.keeps_layer() || edit.layer_id() != id)
    };
    let focus_layer_id = if stays(focus_layer_id) {
        Some(focus_layer_id)
    } else {
        scene
            .meshes()
            .iter()
            .map(SceneMesh::id)
            .find(|id| stays(*id))
    };
    let changed_layers = planned
        .iter()
        .filter(|edit| edit.keeps_layer())
        .map(PlannedEdit::layer_id)
        .collect();
    let removed_layers = planned.iter().filter(|edit| !edit.keeps_layer()).count();
    let Some(focus_layer_id) = focus_layer_id else {
        return SelectionBatchOutcome::refused(SelectionBatchRefusal::Busy);
    };
    if let Err(refusal) = commit_planned_edits(scene, edit_mode, focus_layer_id, command, planned) {
        return SelectionBatchOutcome::refused(refusal);
    }
    SelectionBatchOutcome {
        removed_layers,
        ..SelectionBatchOutcome::completed(structural_apply(), Vec::new(), changed_layers)
    }
}

fn apply_visible_close_holes(
    scene: &mut Scene,
    edit_mode: &mut EditModeController,
    close_holes_limit_mm: Option<f32>,
) -> Result<SelectionBatchOutcome, CoreError> {
    let selection_plan = edit_mode.visible_selection_plan(scene);
    let targets = selection_plan
        .into_iter()
        .map(|selection| (selection.layer_id, selection.selection))
        .collect::<Vec<(SceneMeshId, FaceSelection)>>();
    if targets.is_empty() {
        return Ok(SelectionBatchOutcome::refused(
            SelectionBatchRefusal::NoSelection,
        ));
    }

    let mut planned = Vec::with_capacity(targets.len());
    let mut holes = Vec::with_capacity(targets.len());
    for (layer_id, selection) in targets {
        let Some(source) = scene
            .meshes()
            .iter()
            .find(|entry| entry.id() == layer_id && entry.visible)
        else {
            return Ok(SelectionBatchOutcome::refused(
                SelectionBatchRefusal::StaleSelection,
            ));
        };
        if source.mesh.is_point_cloud() || source.mesh.triangle_count() == 0 {
            return Ok(SelectionBatchOutcome::refused(
                SelectionBatchRefusal::StaleSelection,
            ));
        }
        if selection.len() != source.mesh.triangle_count() {
            return Ok(SelectionBatchOutcome::refused(
                SelectionBatchRefusal::StaleSelection,
            ));
        }
        if has_unconfirmed_units(source) {
            return Ok(SelectionBatchOutcome::refused(
                SelectionBatchRefusal::UnconfirmedUnits(layer_id),
            ));
        }
        let repaired = close_holes_in_mesh(
            &source.mesh,
            &selection,
            close_holes_limit_mm,
            Mat3::from(source.transform.matrix3),
        )?;
        holes.push((layer_id, repaired.report.clone()));
        if close_holes_changes_content(&repaired.report) {
            planned.push(PlannedEdit::Replace {
                layer_id,
                mesh: repaired.mesh,
            });
        }
    }
    // The undo step names a layer the batch changed.
    let Some(focus_layer_id) = planned.first().map(PlannedEdit::layer_id) else {
        return Ok(SelectionBatchOutcome::completed(
            LayerContextApply::default(),
            holes,
            Vec::new(),
        ));
    };

    let changed_layers = planned.iter().map(PlannedEdit::layer_id).collect();
    if let Err(refusal) = commit_planned_edits(
        scene,
        edit_mode,
        focus_layer_id,
        EditModeCommand::CloseHoles,
        planned,
    ) {
        return Ok(SelectionBatchOutcome::refused(refusal));
    }
    Ok(SelectionBatchOutcome::completed(
        structural_apply(),
        holes,
        changed_layers,
    ))
}

fn apply_planned_edit(scene: &mut Scene, edit: PlannedEdit) -> bool {
    let layer_id = edit.layer_id();
    let Some(index) = scene
        .meshes()
        .iter()
        .position(|entry| entry.id() == layer_id)
    else {
        return false;
    };
    let source = scene.meshes()[index].clone();
    match edit {
        PlannedEdit::Replace { mesh, .. } => {
            scene.meshes_mut()[index] = source.with_mesh(mesh);
        }
        PlannedEdit::Remove { .. } => {
            scene.remove(index);
        }
        PlannedEdit::Cut {
            remainder,
            extracted,
            ..
        } => {
            scene.meshes_mut()[index] = source.with_mesh(remainder);
            scene.insert(
                index + 1,
                clone_layer_with_mesh(&source, extracted).with_tint(next_layer_tint(source.tint)),
            );
        }
        PlannedEdit::Separate {
            remainder,
            components,
            ..
        } => {
            scene.meshes_mut()[index] = source.with_mesh(remainder);
            let mut part_tint = source.tint;
            for (offset, mesh) in components.into_iter().enumerate() {
                part_tint = next_layer_tint(part_tint);
                scene.insert(
                    index + 1 + offset,
                    clone_layer_with_mesh(&source, mesh).with_tint(part_tint),
                );
            }
        }
    }
    true
}

#[cfg(test)]
mod tests;
