//! Layer tint presets and context-menu actions applied to scene layers.

use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId};

use crate::ui::palette::RGBA_CHANNELS;
pub use crate::ui::palette::{LAYER_OVERLAY_TINT_PRESETS, LAYER_TINT_PRESETS};

/// Actions the layer context menu can raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerContextAction {
    NextTint,
    ToggleWireframe,
    ToggleShowVertexColors,
    ToggleShowTexture,
    EditMesh,
    BridgeSplit,
    DeleteSelectedFaces,
    CropToSelectedFaces,
    CutSelectionToNewLayer,
    SeparateSelectedComponents,
    CloseHoles,
    InvertNormals,
    RepairMesh,
    UndoLastMeshEdit,
    ExportLayer,
    /// Measure against the opposing scan and paint where they meet.
    Contacts,
    /// Clear this layer's contact marks.
    HideContacts,
    /// Explicit source-unit choice.
    ConfirmMillimeters,
    ConfirmMeters,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerContextRequest {
    pub index: usize,
    pub layer_id: SceneMeshId,
    pub action: LayerContextAction,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerContextApply {
    pub scene_changed: bool,
    pub structural_scene_change: bool,
    pub removed: bool,
}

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

pub fn tint_matches(lhs: [f32; RGBA_CHANNELS], rhs: [f32; RGBA_CHANNELS]) -> bool {
    lhs.into_iter()
        .zip(rhs)
        .all(|(left, right)| left.to_bits() == right.to_bits())
}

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
mod tests {
    use super::*;
    use occluview_core::{Mesh, SceneMesh};

    #[test]
    fn texture_command_hides_scan_colour_and_restores_a_tint_hidden_texture() {
        let mut mesh = coloured_mesh();
        mesh.set_texture(occluview_core::MeshTexture::white_1x1());
        let mut scene = Scene::new();
        scene.add(SceneMesh::new(mesh));
        let off = request(&scene, 0, LayerContextAction::ToggleShowTexture);
        assert!(apply_layer_context_action(&mut scene, off).scene_changed);
        assert!(!scene.meshes()[0].show_texture);
        assert!(!scene.meshes()[0].show_vertex_colors);
        scene.meshes_mut()[0].show_texture = true;
        let on = request(&scene, 0, LayerContextAction::ToggleShowTexture);
        assert!(apply_layer_context_action(&mut scene, on).scene_changed);
        assert!(scene.meshes()[0].show_texture);
        assert!(scene.meshes()[0].show_vertex_colors);
    }

    fn request(scene: &Scene, index: usize, action: LayerContextAction) -> LayerContextRequest {
        LayerContextRequest {
            index,
            layer_id: scene.meshes()[index].id(),
            action,
        }
    }

    fn coloured_mesh() -> Mesh {
        let corner = |position: [f32; 3]| occluview_core::Vertex {
            position,
            normal: [0.0, 0.0, 1.0],
            color: [200, 60, 40, 255],
            uv: [0.0, 0.0],
        };
        Mesh::new(
            None,
            vec![
                corner([0.0, 0.0, 0.0]),
                corner([1.0, 0.0, 0.0]),
                corner([0.0, 1.0, 0.0]),
            ],
            vec![0, 1, 2],
        )
        .unwrap_or_else(|_| Mesh::empty())
    }

    #[test]
    fn an_overlay_colour_on_a_plain_scan_keeps_the_white_base() {
        let mut plain = SceneMesh::new(Mesh::empty());
        plain.show_vertex_colors = true;

        apply_picked_tint(&mut plain, LAYER_OVERLAY_TINT_PRESETS[0].0, true);

        assert!(
            plain.show_vertex_colors,
            "a white base renders the swatch exactly; there is nothing to override"
        );
    }

    #[test]
    fn re_picking_the_current_overlay_colour_is_still_a_pick() {
        let mut coloured = SceneMesh::new(coloured_mesh());
        apply_picked_tint(&mut coloured, LAYER_OVERLAY_TINT_PRESETS[0].0, true);
        coloured.show_vertex_colors = true;

        apply_picked_tint(&mut coloured, LAYER_OVERLAY_TINT_PRESETS[0].0, true);

        assert!(
            !coloured.show_vertex_colors,
            "the second click must override again"
        );
    }

    #[test]
    fn a_tint_riding_along_on_another_edit_overrides_nothing() {
        let mut coloured = SceneMesh::new(coloured_mesh());
        coloured.tint = LAYER_OVERLAY_TINT_PRESETS[0].0;
        coloured.show_vertex_colors = true;

        apply_picked_tint(&mut coloured, LAYER_OVERLAY_TINT_PRESETS[0].0, false);

        assert!(coloured.show_vertex_colors);
    }

    #[test]
    fn an_overlay_colour_wins_over_a_scan_that_carries_its_own_colour() {
        let mut coloured = SceneMesh::new(coloured_mesh());
        coloured.show_vertex_colors = true;

        apply_picked_tint(&mut coloured, LAYER_OVERLAY_TINT_PRESETS[0].0, true);

        assert!(tint_matches(coloured.tint, LAYER_OVERLAY_TINT_PRESETS[0].0));
        assert!(
            !coloured.show_vertex_colors,
            "an overlay colour has to be the colour on screen"
        );
    }

    #[test]
    fn a_model_shade_leaves_a_scan_its_own_colour() {
        let mut coloured = SceneMesh::new(coloured_mesh());
        coloured.show_vertex_colors = true;

        apply_picked_tint(&mut coloured, LAYER_TINT_PRESETS[2].0, true);

        assert!(tint_matches(coloured.tint, LAYER_TINT_PRESETS[2].0));
        assert!(
            coloured.show_vertex_colors,
            "a model shade is not a request to discard scan colour"
        );
    }

    #[test]
    fn cycling_the_tint_walks_the_overlay_colours_too() {
        let last_model = LAYER_TINT_PRESETS[LAYER_TINT_PRESETS.len() - 1].0;
        assert!(tint_matches(
            next_layer_tint(last_model),
            LAYER_OVERLAY_TINT_PRESETS[0].0,
        ));

        let last_overlay = LAYER_OVERLAY_TINT_PRESETS[LAYER_OVERLAY_TINT_PRESETS.len() - 1].0;
        assert!(tint_matches(
            next_layer_tint(last_overlay),
            LAYER_TINT_PRESETS[0].0,
        ));

        let total = LAYER_TINT_PRESETS.len() + LAYER_OVERLAY_TINT_PRESETS.len();
        let mut current = LAYER_TINT_PRESETS[0].0;
        let mut seen = vec![current];
        for _ in 1..total {
            current = next_layer_tint(current);
            assert!(
                !seen.iter().any(|tint| tint_matches(*tint, current)),
                "cycling repeated a colour before covering the palette"
            );
            seen.push(current);
        }
        assert_eq!(seen.len(), total);
    }

    #[test]
    fn layer_context_actions_apply_to_scene_without_rebuilding_meshes() {
        let mut scene = Scene::new();
        scene.add(SceneMesh::new(Mesh::empty()).with_opacity(0.4));
        scene.add(SceneMesh::new(Mesh::empty()));
        scene.add(SceneMesh::new(Mesh::empty()));
        scene.meshes_mut()[2].visible = false;

        let before_tint = scene.meshes()[1].tint;
        let action = request(&scene, 1, LayerContextAction::NextTint);
        let tint = apply_layer_context_action(&mut scene, action);
        assert!(tint.scene_changed);
        assert!(
            scene.meshes()[1]
                .tint
                .iter()
                .zip(before_tint.iter())
                .any(|(left, right)| (*left - *right).abs() > f32::EPSILON)
        );

        let action = request(&scene, 0, LayerContextAction::ToggleWireframe);
        let wire = apply_layer_context_action(&mut scene, action);
        assert!(wire.scene_changed);
        assert!(wire.structural_scene_change);
        assert!(scene.meshes()[0].wireframe);

        let action = request(&scene, 0, LayerContextAction::ToggleWireframe);
        let wire_off = apply_layer_context_action(&mut scene, action);
        assert!(wire_off.scene_changed);
        assert!(wire_off.structural_scene_change);
        assert!(!scene.meshes()[0].wireframe);

        assert!(scene.meshes()[0].show_vertex_colors);
        let action = request(&scene, 0, LayerContextAction::ToggleShowVertexColors);
        let colors_off = apply_layer_context_action(&mut scene, action);
        assert!(colors_off.scene_changed);
        assert!(
            !colors_off.structural_scene_change,
            "a display-only toggle must not force a mesh rebuild"
        );
        assert!(!scene.meshes()[0].show_vertex_colors);

        let action = request(&scene, 0, LayerContextAction::ToggleShowVertexColors);
        let colors_on = apply_layer_context_action(&mut scene, action);
        assert!(colors_on.scene_changed);
        assert!(scene.meshes()[0].show_vertex_colors);

        let action = request(&scene, 1, LayerContextAction::Remove);
        let remove = apply_layer_context_action(&mut scene, action);
        assert!(remove.scene_changed);
        assert!(remove.structural_scene_change);
        assert!(remove.removed);
        assert_eq!(scene.meshes().len(), 2);
    }

    #[test]
    fn layer_context_action_ignores_stale_layer_identity() {
        let mut scene = Scene::new();
        scene.add(SceneMesh::new(Mesh::empty()).with_opacity(0.4));
        let stale_layer_id = SceneMesh::new(Mesh::empty()).id();
        let before_tint = scene.meshes()[0].tint;

        let apply = apply_layer_context_action(
            &mut scene,
            LayerContextRequest {
                index: 0,
                layer_id: stale_layer_id,
                action: LayerContextAction::NextTint,
            },
        );

        assert!(!apply.scene_changed);
        assert!(
            scene.meshes()[0]
                .tint
                .iter()
                .zip(before_tint.iter())
                .all(|(left, right)| (*left - *right).abs() <= f32::EPSILON),
            "a stale layer id must leave the tint alone"
        );
    }
}
