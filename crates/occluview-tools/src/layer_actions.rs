//! Layer tint presets and context-menu actions applied to scene layers.

use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId};

use crate::ui::palette::RGBA_CHANNELS;
pub use crate::ui::palette::{LAYER_OVERLAY_TINT_PRESETS, LAYER_TINT_PRESETS};

/// Actions the layer context menu can raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerContextAction {
    /// Advance the layer to the next palette tint.
    NextTint,
    /// Toggle the wireframe overlay on the layer.
    ToggleWireframe,
    /// Show or hide vertex colors on the layer.
    ToggleShowVertexColors,
    /// Toggle the texture, which also toggles vertex-color display.
    ToggleShowTexture,
    /// Begin face selection and mesh editing on the layer.
    EditMesh,
    /// Open the bridge split tool for the layer.
    BridgeSplit,
    /// Delete the marked faces from every visible layer.
    DeleteSelectedFaces,
    /// Keep only the marked faces on visible layers.
    CropToSelectedFaces,
    /// Move marked faces from visible layers into a new layer.
    CutSelectionToNewLayer,
    /// Move each connected group of marked faces into its own layer.
    SeparateSelectedComponents,
    /// Fill holes around the selected faces on the layer mesh.
    CloseHoles,
    /// Flip the mesh normals on the layer.
    InvertNormals,
    /// Run mesh repair on the layer.
    RepairMesh,
    /// Undo the most recent mesh edit.
    UndoLastMeshEdit,
    /// Open the save dialog to export this layer.
    ExportLayer,
    /// Measure against the opposing scan and paint where they meet.
    Contacts,
    /// Clear this layer's contact marks.
    HideContacts,
    /// Explicit source-unit choice.
    ConfirmMillimeters,
    /// Interpret the layer's source units as meters.
    ConfirmMeters,
    /// Delete the layer from the scene.
    Remove,
}

impl LayerContextAction {
    /// True for actions that edit marked faces of a layer or a visible selection.
    pub fn acts_on_selection(self) -> bool {
        matches!(
            self,
            Self::DeleteSelectedFaces
                | Self::CropToSelectedFaces
                | Self::CutSelectionToNewLayer
                | Self::SeparateSelectedComponents
        )
    }
}

/// One context-menu action request tied to a layer position and identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerContextRequest {
    /// Position of the layer in the scene mesh list.
    pub index: usize,
    /// Identity expected at the index; a mismatch makes the request stale.
    pub layer_id: SceneMeshId,
    /// Action to perform on the matched layer.
    pub action: LayerContextAction,
}

/// Effects reported after applying a layer context-menu action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerContextApply {
    /// Whether the action changed the scene.
    pub scene_changed: bool,
    /// Whether the change needs structural scene handling such as a mesh rebuild.
    pub structural_scene_change: bool,
    /// Whether the target layer was removed from the scene.
    pub removed: bool,
}

/// Apply one context-menu action to its layer; a stale request is ignored.
pub fn apply_layer_context_action(
    scene: &mut Scene,
    request: LayerContextRequest,
) -> LayerContextApply {
    let LayerContextRequest {
        index,
        layer_id,
        action,
    } = request;
    if index >= scene.meshes().len() {
        return LayerContextApply::default();
    }
    if scene.meshes()[index].id() != layer_id {
        return LayerContextApply::default();
    }

    match action {
        LayerContextAction::NextTint => advance_layer_tint(scene, index),
        LayerContextAction::ToggleWireframe => toggle_wireframe(scene, index),
        LayerContextAction::ToggleShowVertexColors => toggle_show_vertex_colors(scene, index),
        LayerContextAction::ToggleShowTexture => toggle_show_texture(scene, index),
        LayerContextAction::InvertNormals
        | LayerContextAction::EditMesh
        | LayerContextAction::BridgeSplit
        | LayerContextAction::DeleteSelectedFaces
        | LayerContextAction::CropToSelectedFaces
        | LayerContextAction::CutSelectionToNewLayer
        | LayerContextAction::SeparateSelectedComponents
        | LayerContextAction::CloseHoles
        | LayerContextAction::RepairMesh
        | LayerContextAction::UndoLastMeshEdit
        | LayerContextAction::ExportLayer
        | LayerContextAction::Contacts
        | LayerContextAction::HideContacts => LayerContextApply::default(),
        LayerContextAction::ConfirmMillimeters | LayerContextAction::ConfirmMeters => {
            LayerContextApply::default()
        }
        LayerContextAction::Remove => {
            let removed = scene.remove(index).is_some();
            LayerContextApply {
                scene_changed: removed,
                structural_scene_change: removed,
                removed,
            }
        }
    }
}

fn advance_layer_tint(scene: &mut Scene, index: usize) -> LayerContextApply {
    let Some(entry) = scene.meshes_mut().get_mut(index) else {
        return LayerContextApply::default();
    };
    // Cycle through the same gate as a picked tint.
    apply_picked_tint(entry, next_layer_tint(entry.tint), true);
    LayerContextApply {
        scene_changed: true,
        ..LayerContextApply::default()
    }
}

fn toggle_wireframe(scene: &mut Scene, index: usize) -> LayerContextApply {
    let Some(entry) = scene.meshes_mut().get_mut(index) else {
        return LayerContextApply::default();
    };
    entry.wireframe = !entry.wireframe;
    LayerContextApply {
        scene_changed: true,
        structural_scene_change: true,
        ..LayerContextApply::default()
    }
}

/// Display-only; no mesh rebuild needed.
fn toggle_show_vertex_colors(scene: &mut Scene, index: usize) -> LayerContextApply {
    let Some(entry) = scene.meshes_mut().get_mut(index) else {
        return LayerContextApply::default();
    };
    entry.show_vertex_colors = !entry.show_vertex_colors;
    LayerContextApply {
        scene_changed: true,
        ..LayerContextApply::default()
    }
}

fn toggle_show_texture(scene: &mut Scene, index: usize) -> LayerContextApply {
    let Some(entry) = scene.meshes_mut().get_mut(index) else {
        return LayerContextApply::default();
    };
    if entry.mesh.texture().is_none() {
        return LayerContextApply::default();
    }
    // The label reflects what is displayed, not the raw texture bit.
    let show = !(entry.show_texture && entry.show_vertex_colors);
    entry.show_texture = show;
    // Texture off shows neutral material, not a vertex-color copy of the scan.
    entry.show_vertex_colors = show;
    LayerContextApply {
        scene_changed: true,
        ..LayerContextApply::default()
    }
}

/// Every palette tint, model shades then overlay colors; the order cycling walks.
fn all_layer_tints() -> impl Iterator<Item = ([f32; RGBA_CHANNELS], crate::i18n::MessageId)> {
    LAYER_TINT_PRESETS
        .into_iter()
        .chain(LAYER_OVERLAY_TINT_PRESETS)
}

/// Return the palette tint that follows `current` when cycling, wrapping around.
pub fn next_layer_tint(current: [f32; RGBA_CHANNELS]) -> [f32; RGBA_CHANNELS] {
    let tints: Vec<([f32; RGBA_CHANNELS], crate::i18n::MessageId)> = all_layer_tints().collect();
    let current_index = tints
        .iter()
        .position(|(color, _)| tint_matches(*color, current))
        .unwrap_or(0);
    tints[(current_index + 1) % tints.len()].0
}

fn is_overlay_tint(tint: [f32; RGBA_CHANNELS]) -> bool {
    LAYER_OVERLAY_TINT_PRESETS
        .iter()
        .any(|(color, _)| tint_matches(*color, tint))
}

/// Apply `tint`; a deliberate pick hides texture and vertex colors.
pub fn apply_picked_tint(entry: &mut SceneMesh, tint: [f32; RGBA_CHANNELS], clicked: bool) {
    let picked = clicked || !tint_matches(entry.tint, tint);
    if picked {
        if entry.mesh.texture().is_some() {
            entry.show_texture = false;
            entry.show_vertex_colors = false;
        }
        if is_overlay_tint(tint) && entry.mesh.carries_color_data() {
            entry.show_vertex_colors = false;
        }
    }
    entry.tint = tint;
}

/// Compare two tints channel by channel using exact bit equality.
pub fn tint_matches(lhs: [f32; RGBA_CHANNELS], rhs: [f32; RGBA_CHANNELS]) -> bool {
    lhs.into_iter()
        .zip(rhs)
        .all(|(left, right)| left.to_bits() == right.to_bits())
}

/// Build a scene layer with `mesh` and the display, transform, and provenance settings
/// of `source`.
pub fn clone_layer_with_mesh(source: &SceneMesh, mesh: Mesh) -> SceneMesh {
    let mut cloned = SceneMesh::new(mesh)
        .with_source_layer_id(source.export_source_layer_id())
        .with_import_provenance(source)
        .with_transform(source.transform)
        .with_tint(source.tint)
        .with_opacity(source.opacity)
        .with_wireframe(source.wireframe)
        .with_show_vertex_colors(source.show_vertex_colors)
        .with_show_texture(source.show_texture);
    cloned.visible = source.visible;
    cloned.show_orientation = source.show_orientation;
    cloned
}

#[cfg(test)]
mod tests;
