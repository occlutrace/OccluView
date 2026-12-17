use super::*;

#[test]
fn matrix_wins_over_translation_when_both_are_present() {
    let node: schema::Node = serde_json::from_value(serde_json::json!({
        "matrix": [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0,
                   0.0, 0.0, 1.0, 0.0, 10.0, 0.0, 0.0, 1.0],
        "translation": [99.0, 99.0, 99.0]
    }))
    .expect("node with matrix and TRS");
    let transform = node_transform(&node).expect("matrix");
    assert_eq!(
        transform.transform_point3(Vec3::ZERO),
        Vec3::new(10.0, 0.0, 0.0)
    );
}

#[test]
fn a_child_reached_through_two_parents_is_rejected() {
    let doc: schema::Document = serde_json::from_value(serde_json::json!({
        "nodes": [{"children": [2]}, {"children": [2]}, {}]
    }))
    .expect("two parents of one child");
    let mut builder = MeshBuilder::new();
    let mut walk = SceneWalk::new(&doc, &[], &mut builder);
    walk.emit_node(0, Mat4::IDENTITY).expect("first root");
    let error = walk
        .emit_node(1, Mat4::IDENTITY)
        .expect_err("the second root must not enter the shared child again");
    assert!(error.to_string().contains("shares a child"), "{error}");
}

#[test]
fn a_node_matrix_must_have_sixteen_elements() {
    let node: schema::Node = serde_json::from_value(serde_json::json!({
        "matrix": [1.0, 0.0, 0.0, 1.0]
    }))
    .expect("node with a short matrix");
    let error = node_transform(&node).expect_err("a four-element matrix is malformed");
    assert!(matches!(&error, FormatError::Malformed { .. }), "{error}");
    assert!(error.to_string().contains("16"), "{error}");
}

#[test]
fn a_node_reference_out_of_range_is_rejected() {
    let doc: schema::Document =
        serde_json::from_value(serde_json::json!({})).expect("empty document");
    let mut builder = MeshBuilder::new();
    let mut walk = SceneWalk::new(&doc, &[], &mut builder);
    let error = walk
        .emit_node(0, Mat4::IDENTITY)
        .expect_err("a node index past the document must be rejected");
    assert!(error.to_string().contains("node out of range"), "{error}");
}

#[test]
fn a_mesh_reference_out_of_range_is_rejected() {
    let doc: schema::Document = serde_json::from_value(serde_json::json!({
        "nodes": [{"mesh": 1}]
    }))
    .expect("node with an unknown mesh");
    let mut builder = MeshBuilder::new();
    let mut walk = SceneWalk::new(&doc, &[], &mut builder);
    let error = walk
        .emit_node(0, Mat4::IDENTITY)
        .expect_err("a mesh index past the document must be rejected");
    assert!(error.to_string().contains("mesh out of range"), "{error}");
}

#[test]
fn a_zero_rotation_quaternion_leaves_the_node_unrotated() {
    let node: schema::Node = serde_json::from_value(serde_json::json!({
        "rotation": [0.0, 0.0, 0.0, 0.0],
        "translation": [1.0, 2.0, 3.0]
    }))
    .expect("node with a zero quaternion");
    let transform = node_transform(&node).expect("zero rotation");
    assert_eq!(
        transform.transform_point3(Vec3::new(1.0, 0.0, 0.0)),
        Vec3::new(2.0, 2.0, 3.0)
    );
}

#[test]
fn an_extreme_rotation_quaternion_is_normalized_without_overflow() {
    let node: schema::Node = serde_json::from_value(serde_json::json!({
        "rotation": [1.0e30, 0.0, 0.0, 0.0],
        "translation": [1.0, 2.0, 3.0]
    }))
    .expect("node with a huge quaternion");
    let transform = node_transform(&node).expect("finite rotation");
    assert_eq!(
        transform.transform_point3(Vec3::new(0.0, 1.0, 0.0)),
        Vec3::new(1.0, 1.0, 3.0)
    );
}

#[test]
fn non_finite_node_transforms_are_refused() {
    for field in ["matrix", "translation", "scale"] {
        let value = if field == "matrix" {
            serde_json::json!([
                1.0e40, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0
            ])
        } else {
            serde_json::json!([1.0e40, 0.0, 0.0])
        };
        let node: schema::Node = serde_json::from_value(serde_json::json!({ field: value }))
            .expect("node with an overflowing number");
        let error = node_transform(&node).expect_err("overflowing transform must be refused");
        assert!(
            error.to_string().contains("must be finite"),
            "{field}: {error}"
        );
    }
}

#[test]
fn a_nested_transform_overflow_is_refused_before_drawing() {
    let doc: schema::Document = serde_json::from_value(serde_json::json!({
        "nodes": [
            {"scale": [1.0e20, 1.0e20, 1.0e20], "children": [1]},
            {"scale": [1.0e20, 1.0e20, 1.0e20]}
        ]
    }))
    .expect("nested scaling nodes");
    let mut builder = MeshBuilder::new();
    let mut walk = SceneWalk::new(&doc, &[], &mut builder);
    let error = walk
        .emit_node(0, Mat4::IDENTITY)
        .expect_err("the nested product overflows f32");
    assert!(error.to_string().contains("not finite"), "{error}");
}
