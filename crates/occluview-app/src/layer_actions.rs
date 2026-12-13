use occluview_core::{Scene, SceneMesh, SceneMeshId};

/// Model tints: warm neutrals for reading a scan's shading.
pub(crate) const LAYER_TINT_PRESETS: [([f32; 4], crate::i18n::MessageId); 10] = [
    (
        occluview_core::DEFAULT_UNTEXTURED_MESH_TINT,
        crate::i18n::message_id!("tint-color-stone-iv"),
    ),
    (
        [0.74, 0.58, 0.32, 1.0],
        crate::i18n::message_id!("tint-color-baked"),
    ),
    (
        [0.92, 0.80, 0.56, 1.0],
        crate::i18n::message_id!("tint-color-plaster"),
    ),
    (
        [0.72, 0.75, 0.68, 1.0],
        crate::i18n::message_id!("tint-color-sage"),
    ),
    (
        [0.82, 0.74, 0.64, 1.0],
        crate::i18n::message_id!("tint-color-wax"),
    ),
    (
        [0.55, 0.65, 0.85, 1.0],
        crate::i18n::message_id!("tint-color-glacier"),
    ),
    (
        [0.85, 0.45, 0.45, 1.0],
        crate::i18n::message_id!("tint-color-coral"),
    ),
    (
        [0.45, 0.75, 0.55, 1.0],
        crate::i18n::message_id!("tint-color-mint"),
    ),
    (
        [0.80, 0.65, 0.85, 1.0],
        crate::i18n::message_id!("tint-color-lilac"),
    ),
    (
        [0.85, 0.75, 0.35, 1.0],
        crate::i18n::message_id!("tint-color-amber"),
    ),
];

/// Overlay tints: saturated colours for telling two scans apart. Values are
/// multiplied into the shaded colour, so the swatch is what the viewport draws.
/// Ordered as contrasting pairs, strongest first.
pub(crate) const LAYER_OVERLAY_TINT_PRESETS: [([f32; 4], crate::i18n::MessageId); 8] = [
    (
        [0.03, 0.15, 0.79, 1.0],
        crate::i18n::message_id!("tint-color-cobalt"),
    ),
    (
        [0.89, 0.24, 0.00, 1.0],
        crate::i18n::message_id!("tint-color-tangerine"),
    ),
    (
        [0.25, 0.11, 0.87, 1.0],
        crate::i18n::message_id!("tint-color-violet"),
    ),
    (
        [0.39, 0.64, 0.01, 1.0],
        crate::i18n::message_id!("tint-color-lime"),
    ),
    (
        [0.01, 0.39, 0.35, 1.0],
        crate::i18n::message_id!("tint-color-teal"),
    ),
    (
        [0.75, 0.05, 0.39, 1.0],
        crate::i18n::message_id!("tint-color-magenta"),
    ),
    (
        [0.72, 0.02, 0.06, 1.0],
        crate::i18n::message_id!("tint-color-crimson"),
    ),
    (
        [0.10, 0.18, 0.28, 1.0],
        crate::i18n::message_id!("tint-color-slate"),
    ),
];

/// Every action the layer context menu can raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayerContextAction {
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
    /// Read this layer's occlusal contacts: measure it against the scan it
    /// bites against and paint where they meet.
    Contacts,
    /// Take the contact marks off this layer.
    HideContacts,
    /// Explicit source-unit choice for this layer.
    ConfirmMillimeters,
    ConfirmMeters,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LayerContextRequest {
    pub(crate) index: usize,
    pub(crate) layer_id: SceneMeshId,
    pub(crate) action: LayerContextAction,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LayerContextApply {
    pub(crate) scene_changed: bool,
    pub(crate) structural_scene_change: bool,
    pub(crate) removed: bool,
}

pub(crate) fn apply_layer_context_action(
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

/// Display-only: it only changes the per-mesh GPU uniform, never mesh
/// topology, so no structural rebuild is needed.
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
    // The label reflects what is actually displayed. A tint may have hidden
    // the scan while leaving its texture preference set, so toggling the raw
    // texture bit would do the opposite of the visible command.
    let show = !(entry.show_texture && entry.show_vertex_colors);
    entry.show_texture = show;
    // Turning the scan texture off shows neutral material, rather than an
    // almost identical vertex-colour copy of the same scan.
    entry.show_vertex_colors = show;
    LayerContextApply {
        scene_changed: true,
        ..LayerContextApply::default()
    }
}

/// Every tint the palette offers, model shades first then overlay colours —
/// the order the popup lists them in, and the order cycling walks.
pub(crate) fn all_layer_tints() -> impl Iterator<Item = ([f32; 4], crate::i18n::MessageId)> {
    LAYER_TINT_PRESETS
        .into_iter()
        .chain(LAYER_OVERLAY_TINT_PRESETS)
}

/// The next tint in the full palette, wrapping to the first.
pub(crate) fn next_layer_tint(current: [f32; 4]) -> [f32; 4] {
    let tints: Vec<([f32; 4], crate::i18n::MessageId)> = all_layer_tints().collect();
    let current_index = tints
        .iter()
        .position(|(color, _)| tint_matches(*color, current))
        .unwrap_or(0);
    tints[(current_index + 1) % tints.len()].0
}

/// Whether `tint` is one of the overlay colours.
fn is_overlay_tint(tint: [f32; 4]) -> bool {
    LAYER_OVERLAY_TINT_PRESETS
        .iter()
        .any(|(color, _)| tint_matches(*color, tint))
}

/// Apply `tint` to `entry`. `clicked` marks a deliberate pick; a pick turns
/// off texture and vertex colours so the chosen tint is what is drawn.
pub(crate) fn apply_picked_tint(entry: &mut SceneMesh, tint: [f32; 4], clicked: bool) {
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

pub(crate) fn tint_matches(lhs: [f32; 4], rhs: [f32; 4]) -> bool {
    lhs.into_iter()
        .zip(rhs)
        .all(|(left, right)| left.to_bits() == right.to_bits())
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

    /// A one-triangle mesh whose vertices carry a real colour, so
    /// `carries_color_data` is true the way a colour-bearing scan's is.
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
        // A colourless scan is white under the tint, so nothing needs overriding.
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
        // A click asks to see the colour again even when the value is unchanged.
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
        // Only a swatch click may fire the overrides.
        let mut coloured = SceneMesh::new(coloured_mesh());
        coloured.tint = LAYER_OVERLAY_TINT_PRESETS[0].0;
        coloured.show_vertex_colors = true;

        apply_picked_tint(&mut coloured, LAYER_OVERLAY_TINT_PRESETS[0].0, false);

        assert!(coloured.show_vertex_colors);
    }

    #[test]
    fn an_overlay_colour_wins_over_a_scan_that_carries_its_own_colour() {
        // An overlay colour has to be the colour on screen, not the scan darkened.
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
        // Model shades are warm neutrals that sit under the scan's own colour.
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
        // Either group steps into the other, so cycling covers the whole palette.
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

        // And every colour in the palette is reachable from any starting point.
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
        assert!(scene.meshes()[1]
            .tint
            .iter()
            .zip(before_tint.iter())
            .any(|(left, right)| (*left - *right).abs() > f32::EPSILON));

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
