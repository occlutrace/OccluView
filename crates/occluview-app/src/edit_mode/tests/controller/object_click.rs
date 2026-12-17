use super::*;

#[test]
fn object_click_selects_whole_component_accumulating_with_shift_unmark() {
    let mesh = two_object_soup_mesh("multi-object")
        .expect("required test setup or expected result was missing");
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&scene.meshes()[layer_index], &scene));
    assert!(controller.set_object_mode(true));

    assert!(controller.select_component_hit(&scene, pick_hit(layer_index, layer_id, 0), false));
    let selection = controller
        .selected_faces_for_layer(layer_id)
        .expect("required test setup or expected result was missing");
    assert_eq!(selection.as_slice(), &[true, true, false, false]);

    assert!(controller.select_component_hit(&scene, pick_hit(layer_index, layer_id, 3), false));
    let selection = controller
        .selected_faces_for_layer(layer_id)
        .expect("required test setup or expected result was missing");
    assert_eq!(selection.as_slice(), &[true, true, true, true]);

    assert!(controller.select_component_hit(&scene, pick_hit(layer_index, layer_id, 1), true));
    let selection = controller
        .selected_faces_for_layer(layer_id)
        .expect("required test setup or expected result was missing");
    assert_eq!(selection.as_slice(), &[false, false, true, true]);

    assert!(controller.select_component_hit(&scene, pick_hit(layer_index, layer_id, 0), false));
    assert!(controller.select_component_hit(&scene, pick_hit(layer_index, layer_id, 0), false));
    let selection = controller
        .selected_faces_for_layer(layer_id)
        .expect("required test setup or expected result was missing");
    assert_eq!(selection.as_slice(), &[true, true, true, true]);
}

#[test]
fn object_click_on_a_different_layer_is_a_noop() {
    let mesh = two_object_soup_mesh("multi-object")
        .expect("required test setup or expected result was missing");
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&scene.meshes()[layer_index], &scene));
    assert!(controller.set_object_mode(true));

    let stale_layer_id = SceneMesh::new(Mesh::empty()).id();
    assert!(!controller.select_component_hit(
        &scene,
        pick_hit(layer_index, stale_layer_id, 0),
        false,
    ));
    assert_eq!(controller.selected_face_count(), 0);
    assert_eq!(
        controller.selected_layer_id(),
        Some(scene.meshes()[layer_index].id()),
        "a stale layer hit must not change the active layer"
    );
}
