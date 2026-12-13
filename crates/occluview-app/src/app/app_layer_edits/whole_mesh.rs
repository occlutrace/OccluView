//! Layer mesh ops (Close Holes / Keep Largest / Invert Normals): dispatch with
//! content no-ops that leave the mesh untouched, plus the operator status lines.

use super::super::{
    EditModeCommand, LayerContextAction, LayerContextApply, LayerContextRequest, PathBuf, Scene,
    SceneContext,
};
use super::resolve_layer;
use super::cut_separate::structural_apply;
use occluview_core::{CoreError, Mesh};
use occluview_mesh_edit::{
    fill_selected_holes_in_mesh, invert_mesh_orientation, CoreMeshEditResult, FaceSelection,
    MeshEditOptions, MeshEditReport,
};
use std::sync::Arc;

/// Generous ceiling for interactive Close Holes. With the mm slider set, the
/// edge count is only a safety valve and must not refuse a legitimate hole on a
/// dense scan. The kernel owns the value: the selection gate takes the larger
/// of the option and the constant, so a stale local copy cannot lower the cap.
use occluview_mesh_edit::CLOSE_HOLES_EDGE_CEILING;

pub(super) fn apply_layer_mesh_edit_action_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
    request: LayerContextRequest,
) -> LayerContextApply {
    let Some((entry, layer_label)) = resolve_layer(scene, paths, &request, &app.ui.locale) else {
        return LayerContextApply::default();
    };
    let Some(command) = edit_command_for_layer_action(request.action) else {
        return LayerContextApply::default();
    };

    let selection = if matches!(
        request.action,
        LayerContextAction::CloseHoles | LayerContextAction::InvertNormals
    ) {
        app.document
            .edit_mode
            .selected_faces_for_layer(request.layer_id)
            .filter(|selection| selection.selected_count() > 0)
    } else {
        None
    };
    if request.action == LayerContextAction::CloseHoles && selection.is_none() {
        app.scene_ui.status_message = Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("edit-select-faces-first")),
        );
        return LayerContextApply::default();
    }

    let Some(token) = app.document.edit_mode.begin_layer_edit(entry, command) else {
        return super::refuse_busy_layer_edit(app.scene_ui, &app.ui.locale);
    };

    // Close Holes is always selection-scoped in the interactive app;
    // whole-mesh repair is an internal/CLI operation.
    let close_holes_limit_mm = None;

    match apply_layer_mesh_edit(
        scene,
        request,
        selection.as_ref(),
        close_holes_limit_mm,
    ) {
        Ok((apply, report)) => {
            if apply.scene_changed {
                let status = edit_status(
                    &layer_label,
                    request.action,
                    report.as_ref(),
                    close_holes_limit_mm,
                    true,
                    &app.ui.locale,
                );
                super::commit_layer_edit(
                    app.document,
                    app.scene_ui,
                    &app.ui.locale,
                    &mut app.ui.app_error,
                    token,
                    request.layer_id,
                    super::LayerEditResolution::Applied {
                        changed: true,
                        status,
                    },
                );
            } else {
                let status = edit_status(
                    &layer_label,
                    request.action,
                    report.as_ref(),
                    close_holes_limit_mm,
                    false,
                    &app.ui.locale,
                );
                super::commit_layer_edit(
                    app.document,
                    app.scene_ui,
                    &app.ui.locale,
                    &mut app.ui.app_error,
                    token,
                    request.layer_id,
                    super::LayerEditResolution::Applied {
                        changed: false,
                        status,
                    },
                );
            }
            apply
        }
        Err(error) => {
            super::commit_layer_edit(
                app.document,
                app.scene_ui,
                &app.ui.locale,
                &mut app.ui.app_error,
                token,
                request.layer_id,
                super::LayerEditResolution::Failed { error, layer_label },
            );
            LayerContextApply::default()
        }
    }
}

pub(super) fn edit_command_for_layer_action(action: LayerContextAction) -> Option<EditModeCommand> {
    match action {
        LayerContextAction::CloseHoles => Some(EditModeCommand::CloseHoles),
        LayerContextAction::InvertNormals => Some(EditModeCommand::InvertNormals),
        LayerContextAction::DeleteSelectedFaces => Some(EditModeCommand::DeleteSelectedFaces),
        LayerContextAction::CropToSelectedFaces => Some(EditModeCommand::CropToSelectedFaces),
        LayerContextAction::CutSelectionToNewLayer => Some(EditModeCommand::CutSelectionToNewLayer),
        LayerContextAction::SeparateSelectedComponents => {
            Some(EditModeCommand::SeparateSelectedComponents)
        }
        _ => None,
    }
}

/// Selection-only entry point without an mm budget.
#[cfg(test)]
pub(super) fn apply_layer_mesh_edit_action(
    scene: &mut Scene,
    request: LayerContextRequest,
    selection: Option<&FaceSelection>,
) -> Result<(LayerContextApply, Option<MeshEditReport>), CoreError> {
    apply_layer_mesh_edit(scene, request, selection, None)
}

/// Runs a layer action; the mm budget applies to Close Holes only.
pub(super) fn apply_layer_mesh_edit(
    scene: &mut Scene,
    request: LayerContextRequest,
    selection: Option<&FaceSelection>,
    close_holes_limit_mm: Option<f32>,
) -> Result<(LayerContextApply, Option<MeshEditReport>), CoreError> {
    let LayerContextRequest {
        index,
        layer_id,
        action,
    } = request;
    let Some(entry) = scene.meshes_mut().get_mut(index) else {
        return Ok((LayerContextApply::default(), None));
    };
    if entry.id() != layer_id {
        return Ok((LayerContextApply::default(), None));
    }

    let edited = match action {
        LayerContextAction::CloseHoles => {
            let Some(selection) = selection else {
                return Ok((LayerContextApply::default(), None));
            };
            close_holes_in_mesh(&entry.mesh, selection, close_holes_limit_mm)?
        }
        LayerContextAction::InvertNormals => invert_mesh_orientation(&entry.mesh, selection)?,
        _ => return Ok((LayerContextApply::default(), None)),
    };

    // Content no-op (nothing filled / nothing dropped / nothing moved): leave
    // the mesh alone so the caller reports a no-op status instead of recording
    // an edit. The report still rides along so a no-op can say so.
    let content_changed = match action {
        LayerContextAction::CloseHoles => close_holes_changes_content(&edited.report),
        _ => true,
    };
    if !content_changed {
        return Ok((LayerContextApply::default(), Some(edited.report)));
    }

    entry.mesh = Arc::new(edited.mesh);
    Ok((structural_apply(), Some(edited.report)))
}

/// Cleanup and topology changes are edits even when no cap can be completed.
pub(super) fn close_holes_changes_content(report: &MeshEditReport) -> bool {
    report.filled_holes > 0
        || report.removed_triangles > 0
        || report.healed_rims > 0
        || report.input_vertices != report.output_vertices
}

/// Canonical Close Holes kernel shared by the layer menu and the scene-wide
/// Mesh Editor action. Building the options here keeps the two entry points
/// from drifting into different repair behaviour.
pub(super) fn close_holes_in_mesh(
    mesh: &Mesh,
    selection: &FaceSelection,
    close_holes_limit_mm: Option<f32>,
) -> Result<CoreMeshEditResult, CoreError> {
    fill_selected_holes_in_mesh(mesh, selection, close_holes_options(close_holes_limit_mm))
}

/// Interactive options: the mm perimeter gates rims when set, the edge
/// ceiling is only a safety cap; default callers keep the plain edge cap.
fn close_holes_options(close_holes_limit_mm: Option<f32>) -> MeshEditOptions {
    match close_holes_limit_mm {
        Some(limit_mm) => MeshEditOptions {
            compact_vertices: true,
            max_boundary_loop: CLOSE_HOLES_EDGE_CEILING,
            max_rim_perimeter_mm: Some(limit_mm),
            // Heal the jagged cut rim first so the socket closes instead of
            // reporting damaged rims.
            heal_boundary_rims: true,
            ..MeshEditOptions::default()
        },
        None => MeshEditOptions {
            compact_vertices: true,
            heal_boundary_rims: true,
            ..MeshEditOptions::default()
        },
    }
}

/// Status for a layer edit, mm-aware for Close Holes.
#[expect(clippy::too_many_arguments)]
fn edit_status(
    layer_label: &str,
    action: LayerContextAction,
    report: Option<&MeshEditReport>,
    close_holes_limit_mm: Option<f32>,
    changed: bool,
    locale: &crate::i18n::LocaleManager,
) -> String {
    if action == LayerContextAction::CloseHoles {
        return close_holes_status(layer_label, report, close_holes_limit_mm, changed, locale);
    }
    if changed {
        layer_edit_status(layer_label, action, locale)
    } else {
        noop_status(layer_label, locale)
    }
}

/// Close Holes status. Partial success reports kept-open rims by category
/// (counts where present, the mm limit on oversize skips) and never claims
/// "no holes" when loops were refused.
pub(super) fn close_holes_status(
    layer_label: &str,
    report: Option<&MeshEditReport>,
    close_holes_limit_mm: Option<f32>,
    changed: bool,
    locale: &crate::i18n::LocaleManager,
) -> String {
    let (filled, border, oversize, damaged, partial, healed) =
        report.map_or((0, 0, 0, 0, 0, 0), |report| {
            (
                report.filled_holes,
                report.skipped_border_rims,
                report.skipped_oversize_rims,
                report.skipped_damaged_rims,
                report.skipped_partial_rims,
                report.healed_rims,
            )
        });
    let mut segments: Vec<String> = Vec::new();
    if healed > 0 {
        // The rim was cleaned before capping, so the socket closed instead of
        // leaving nick rims.
        segments.push(locale.tr_plural(
            crate::i18n::message_id!("holes-seg-healed"),
            &[],
            &[("n", healed)],
        ));
    }
    if border > 0 {
        segments.push(locale.tr(crate::i18n::message_id!("holes-seg-border")));
    }
    if oversize > 0 {
        segments.push(match close_holes_limit_mm {
            Some(limit_mm) => locale.tr_with(
                crate::i18n::message_id!("holes-seg-oversize-limit"),
                &[
                    ("n", &oversize.to_string()),
                    (
                        "limit",
                        &locale.number_format().decimal(f64::from(limit_mm), 0),
                    ),
                ],
            ),
            None => locale.tr_plural(
                crate::i18n::message_id!("holes-seg-oversize"),
                &[],
                &[("n", oversize)],
            ),
        });
    }
    if damaged > 0 {
        segments.push(locale.tr_plural(
            crate::i18n::message_id!("holes-seg-damaged"),
            &[],
            &[("n", damaged)],
        ));
    }
    if partial > 0 {
        // A hole that runs out of marked faces stays open; nothing else on
        // screen explains why.
        segments.push(locale.tr_plural(
            crate::i18n::message_id!("holes-seg-partial"),
            &[],
            &[("n", partial)],
        ));
    }

    if !changed {
        return if segments.is_empty() {
            locale.tr_with(
                crate::i18n::message_id!("holes-nothing"),
                &[("layer", layer_label)],
            )
        } else {
            locale.tr_with(
                crate::i18n::message_id!("holes-partial"),
                &[("segments", &segments.join(", ")), ("layer", layer_label)],
            )
        };
    }
    let closed = locale.tr_plural(
        crate::i18n::message_id!("holes-closed"),
        &[],
        &[("filled", filled)],
    );
    if segments.is_empty() {
        locale.tr_with(
            crate::i18n::message_id!("holes-closed-detail"),
            &[("closed", &closed), ("layer", layer_label)],
        )
    } else {
        locale.tr_with(
            crate::i18n::message_id!("holes-closed-segments"),
            &[
                ("closed", &closed),
                ("segments", &segments.join(", ")),
                ("layer", layer_label),
            ],
        )
    }
}

/// Status for a whole-mesh op (other than Close Holes) that changed nothing.
fn noop_status(layer_label: &str, locale: &crate::i18n::LocaleManager) -> String {
    locale.tr_with(
        crate::i18n::message_id!("edit-no-changes"),
        &[("layer", layer_label)],
    )
}

pub(super) fn layer_edit_status(
    layer_label: &str,
    action: LayerContextAction,
    locale: &crate::i18n::LocaleManager,
) -> String {
    // Action labels render through the `batchedit-*` catalog keys.
    let action_key = match action {
        LayerContextAction::InvertNormals => crate::i18n::message_id!("batchedit-invert"),
        LayerContextAction::DeleteSelectedFaces => crate::i18n::message_id!("batchedit-delete"),
        LayerContextAction::CropToSelectedFaces => crate::i18n::message_id!("batchedit-crop"),
        LayerContextAction::CutSelectionToNewLayer => crate::i18n::message_id!("batchedit-cut"),
        LayerContextAction::SeparateSelectedComponents => {
            crate::i18n::message_id!("batchedit-separate")
        }
        _ => crate::i18n::message_id!("batchedit-edited"),
    };
    locale.tr_with(
        crate::i18n::message_id!("edit-applied-status"),
        &[("action", &locale.tr(action_key)), ("layer", layer_label)],
    )
}

// Batch action labels render through the `batch-*` catalog keys.
pub(crate) fn batch_action_label(
    action: LayerContextAction,
    locale: &crate::i18n::LocaleManager,
) -> String {
    let key = match action {
        LayerContextAction::CloseHoles => crate::i18n::message_id!("batch-close-holes"),
        LayerContextAction::DeleteSelectedFaces => crate::i18n::message_id!("batch-delete"),
        LayerContextAction::CropToSelectedFaces => crate::i18n::message_id!("batch-crop"),
        LayerContextAction::CutSelectionToNewLayer => crate::i18n::message_id!("batch-cut"),
        LayerContextAction::SeparateSelectedComponents => {
            crate::i18n::message_id!("batch-separate")
        }
        _ => crate::i18n::message_id!("batch-edited"),
    };
    locale.tr(key)
}
