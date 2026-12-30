//! Close Holes and Invert Normals layer actions, the shared Close Holes kernel,
//! and the action and status text shared with the selection batch editor.

use std::path::PathBuf;

use glam::Mat3;
use occluview_core::{CoreError, Mesh, Scene};
use occluview_mesh_edit::{
    CoreMeshEditResult, FaceSelection, MeshEditOptions, MeshEditReport,
    fill_selected_holes_in_mesh, invert_mesh_orientation,
};

use crate::app::SceneContext;
use crate::app::layer_export::has_unconfirmed_units;
use crate::edit_mode::EditModeCommand;
use crate::i18n::{LocaleManager, message_id};
use crate::layer_actions::{LayerContextAction, LayerContextApply, LayerContextRequest};

use super::{
    LayerEditCommit, LayerEditResolution, commit_layer_edit, refuse_busy_layer_edit, resolve_layer,
    structural_apply,
};

/// Tolerance used to treat a millimeter limit as a whole number of decimals.
const LIMIT_DECIMAL_TOLERANCE: f64 = 1.0e-4;
/// Scale factor for testing tenths of a millimeter.
const TENTH_SCALE: f64 = 10.0;
/// Scale factor for testing hundredths of a millimeter.
const HUNDREDTH_SCALE: f64 = 100.0;
/// Maximum number of decimal places shown for a millimeter limit.
const MAX_LIMIT_DECIMALS: usize = 3;

/// Apply Close Holes or Invert Normals to one layer and record the edit result.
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
    // Hole limits are millimeters, so a layer whose size is still a guess is refused.
    if request.action == LayerContextAction::CloseHoles && has_unconfirmed_units(entry) {
        app.scene_ui.status_message = Some(app.ui.locale.tr_with(
            message_id!("repair-units-unconfirmed"),
            &[("layer", &layer_label)],
        ));
        return LayerContextApply::default();
    }

    // Close Holes fills around the marked faces; Invert Normals flips the whole layer.
    let selection = if request.action == LayerContextAction::CloseHoles {
        app.document
            .edit_mode
            .selected_faces_for_layer(request.layer_id)
            .filter(|selection| selection.selected_count() > 0)
    } else {
        None
    };
    // Close Holes needs a face selection here; Repair Mesh handles whole-mesh repair.
    if request.action == LayerContextAction::CloseHoles && selection.is_none() {
        app.scene_ui.status_message =
            Some(app.ui.locale.tr(message_id!("edit-select-faces-first")));
        return LayerContextApply::default();
    }

    let Some(token) = app.document.edit_mode.begin_layer_edit(entry, command) else {
        return refuse_busy_layer_edit(app.scene_ui, &app.ui.locale);
    };

    match apply_layer_mesh_edit(scene, request, selection.as_ref()) {
        Ok((apply, report)) => {
            let status = edit_status(
                &layer_label,
                request.action,
                report.as_ref(),
                apply.scene_changed,
                &app.ui.locale,
            );
            commit_layer_edit(LayerEditCommit {
                document: app.document,
                scene_ui: app.scene_ui,
                locale: &app.ui.locale,
                app_error: &mut app.ui.app_error,
                token,
                layer_id: request.layer_id,
                resolution: LayerEditResolution::Applied {
                    changed: apply.scene_changed,
                    status,
                },
            });
            apply
        }
        Err(error) => {
            commit_layer_edit(LayerEditCommit {
                document: app.document,
                scene_ui: app.scene_ui,
                locale: &app.ui.locale,
                app_error: &mut app.ui.app_error,
                token,
                layer_id: request.layer_id,
                resolution: LayerEditResolution::Failed { error, layer_label },
            });
            LayerContextApply::default()
        }
    }
}

/// The edit-mode command paired with `action`, or `None` when the action starts no edit session.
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

/// Applies Close Holes or Invert Normals to one layer.
pub(super) fn apply_layer_mesh_edit(
    scene: &mut Scene,
    request: LayerContextRequest,
    selection: Option<&FaceSelection>,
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
            close_holes_in_mesh(
                &entry.mesh,
                selection,
                None,
                Mat3::from(entry.transform.matrix3),
            )?
        }
        LayerContextAction::InvertNormals => invert_mesh_orientation(&entry.mesh, selection)?,
        _ => return Ok((LayerContextApply::default(), None)),
    };

    // Content no-op: leave the mesh alone, but pass the report so the status can say so.
    let content_changed = match action {
        LayerContextAction::CloseHoles => close_holes_changes_content(&edited.report),
        _ => true,
    };
    if !content_changed {
        return Ok((LayerContextApply::default(), Some(edited.report)));
    }

    let replacement = entry.with_mesh(edited.mesh);
    *entry = replacement;
    Ok((structural_apply(), Some(edited.report)))
}

/// Whether a Close Holes report records a mesh change.
pub(super) fn close_holes_changes_content(report: &MeshEditReport) -> bool {
    report.filled_holes > 0
        || report.removed_triangles > 0
        || report.healed_rims > 0
        || report.input_vertices != report.output_vertices
}

/// Canonical Close Holes kernel shared by the layer menu and the Mesh Editor.
pub(super) fn close_holes_in_mesh(
    mesh: &Mesh,
    selection: &FaceSelection,
    rim_limit: Option<f32>,
    units_to_mm: Mat3,
) -> Result<CoreMeshEditResult, CoreError> {
    fill_selected_holes_in_mesh(mesh, selection, close_holes_options(rim_limit, units_to_mm))
}

/// Close Holes options: compacts output and heals cut rims; `rim_limit` caps the rim
/// perimeter in millimeters measured through `units_to_mm`.
fn close_holes_options(rim_limit: Option<f32>, units_to_mm: Mat3) -> MeshEditOptions {
    MeshEditOptions {
        compact_vertices: true,
        max_rim_perimeter_mm: rim_limit,
        units_to_mm,
        // Heal jagged cut rims before capping.
        heal_boundary_rims: true,
        ..MeshEditOptions::default()
    }
}

/// Close Holes gets its rim-category status; other actions report applied or unchanged.
fn edit_status(
    layer_label: &str,
    action: LayerContextAction,
    report: Option<&MeshEditReport>,
    changed: bool,
    locale: &LocaleManager,
) -> String {
    if action == LayerContextAction::CloseHoles {
        return close_holes_status(layer_label, report, None, changed, locale);
    }
    if changed {
        layer_edit_status(layer_label, action, locale)
    } else {
        noop_status(layer_label, locale)
    }
}

/// Close Holes status; reports kept-open rims by category.
pub(super) fn close_holes_status(
    layer_label: &str,
    report: Option<&MeshEditReport>,
    close_holes_limit_mm: Option<f32>,
    changed: bool,
    locale: &LocaleManager,
) -> String {
    let (filled, segments) = close_holes_segments(report, close_holes_limit_mm, locale);

    if !changed {
        return if segments.is_empty() {
            locale.tr_with(message_id!("holes-nothing"), &[("layer", layer_label)])
        } else {
            locale.tr_with(
                message_id!("holes-partial"),
                &[("segments", &segments.join(", ")), ("layer", layer_label)],
            )
        };
    }
    let closed = locale.tr_plural(message_id!("holes-closed"), &[], &[("filled", filled)]);
    if segments.is_empty() {
        locale.tr_with(
            message_id!("holes-closed-detail"),
            &[("closed", &closed), ("layer", layer_label)],
        )
    } else {
        locale.tr_with(
            message_id!("holes-closed-segments"),
            &[
                ("closed", &closed),
                ("segments", &segments.join(", ")),
                ("layer", layer_label),
            ],
        )
    }
}

fn close_holes_segments(
    report: Option<&MeshEditReport>,
    close_holes_limit_mm: Option<f32>,
    locale: &LocaleManager,
) -> (usize, Vec<String>) {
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
        segments.push(locale.tr_plural(message_id!("holes-seg-healed"), &[], &[("n", healed)]));
    }
    if border > 0 {
        segments.push(locale.tr(message_id!("holes-seg-border")));
    }
    if oversize > 0 {
        segments.push(match close_holes_limit_mm {
            Some(limit_mm) => {
                let limit_text = locale
                    .number_format()
                    .decimal(f64::from(limit_mm), limit_decimals(limit_mm));
                locale.tr_plural(
                    message_id!("holes-seg-oversize-limit"),
                    &[("limit", &limit_text)],
                    &[("n", oversize)],
                )
            }
            None => locale.tr_plural(message_id!("holes-seg-oversize"), &[], &[("n", oversize)]),
        });
    }
    if damaged > 0 {
        segments.push(locale.tr_plural(message_id!("holes-seg-damaged"), &[], &[("n", damaged)]));
    }
    if partial > 0 {
        segments.push(locale.tr_plural(message_id!("holes-seg-partial"), &[], &[("n", partial)]));
    }
    (filled, segments)
}

/// Decimal places (0 to 3) shown for a finite millimeter limit: whole, tenth,
/// hundredth, otherwise thousandth; non-finite input returns 0.
fn limit_decimals(limit_mm: f32) -> usize {
    if !limit_mm.is_finite() {
        return 0;
    }
    let value = f64::from(limit_mm);
    if (value - value.round()).abs() < LIMIT_DECIMAL_TOLERANCE {
        0
    } else if (value * TENTH_SCALE - (value * TENTH_SCALE).round()).abs() / TENTH_SCALE
        < LIMIT_DECIMAL_TOLERANCE
    {
        1
    } else if (value * HUNDREDTH_SCALE - (value * HUNDREDTH_SCALE).round()).abs() / HUNDREDTH_SCALE
        < LIMIT_DECIMAL_TOLERANCE
    {
        2
    } else {
        MAX_LIMIT_DECIMALS
    }
}

fn noop_status(layer_label: &str, locale: &LocaleManager) -> String {
    locale.tr_with(message_id!("edit-no-changes"), &[("layer", layer_label)])
}

/// Status line naming `action` and `layer_label` for an applied layer edit.
fn layer_edit_status(
    layer_label: &str,
    action: LayerContextAction,
    locale: &LocaleManager,
) -> String {
    // Action labels render through the `batchedit-*` catalog keys.
    let action_key = match action {
        LayerContextAction::InvertNormals => message_id!("batchedit-invert"),
        LayerContextAction::DeleteSelectedFaces => message_id!("batchedit-delete"),
        LayerContextAction::CropToSelectedFaces => message_id!("batchedit-crop"),
        LayerContextAction::CutSelectionToNewLayer => message_id!("batchedit-cut"),
        LayerContextAction::SeparateSelectedComponents => {
            message_id!("batchedit-separate")
        }
        _ => message_id!("batchedit-edited"),
    };
    locale.tr_with(
        message_id!("edit-applied-status"),
        &[("action", &locale.tr(action_key)), ("layer", layer_label)],
    )
}

/// Localized label for a selection batch action.
pub(super) fn batch_action_label(action: LayerContextAction, locale: &LocaleManager) -> String {
    let key = match action {
        LayerContextAction::CloseHoles => message_id!("batch-close-holes"),
        LayerContextAction::DeleteSelectedFaces => message_id!("batch-delete"),
        LayerContextAction::CropToSelectedFaces => message_id!("batch-crop"),
        LayerContextAction::CutSelectionToNewLayer => message_id!("batch-cut"),
        LayerContextAction::SeparateSelectedComponents => {
            message_id!("batch-separate")
        }
        _ => message_id!("batch-edited"),
    };
    locale.tr(key)
}
