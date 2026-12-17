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
