//! Walk the glTF node hierarchy, transforms and scene materials.

use glam::{Mat4, Quat, Vec3};
use occluview_core::MeshBuilder;

use super::error::malformed;
use super::primitive::emit_primitive;
use super::schema;
use crate::error::FormatError;

/// Nodes already entered; a repeat is malformed, bounding cycles and shared children.
struct VisitedNodes(Vec<bool>);

/// Exclusive node nesting bound; a node at this depth is rejected.
pub(super) const MAX_NODE_DEPTH: u32 = 256;

impl VisitedNodes {
    fn for_document(doc: &schema::Document) -> Self {
        Self(vec![false; doc.nodes.len()])
    }

    fn enter(&mut self, node_idx: usize) -> Result<(), FormatError> {
        match self.0.get_mut(node_idx) {
            Some(seen) if *seen => Err(malformed("node graph is cyclic or shares a child node")),
            Some(seen) => {
                *seen = true;
                Ok(())
            }
            // Out of range is left to the lookup that follows.
            None => Ok(()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SceneMaterial {
    NoPrimitives,
    Unassigned,
    Assigned(usize),
}

/// Walks the scene nodes and appends their triangle primitives to one builder.
pub(super) struct SceneWalk<'a> {
    doc: &'a schema::Document,
    bin_chunk: &'a [u8],
    builder: &'a mut MeshBuilder,
    visited: VisitedNodes,
    material: SceneMaterial,
}

impl<'a> SceneWalk<'a> {
    pub(super) fn new(
        doc: &'a schema::Document,
        bin_chunk: &'a [u8],
        builder: &'a mut MeshBuilder,
    ) -> Self {
        let visited = VisitedNodes::for_document(doc);
        Self {
            doc,
            bin_chunk,
            builder,
            visited,
            material: SceneMaterial::NoPrimitives,
        }
    }

    pub(super) fn emit_node(
        &mut self,
        node_idx: usize,
        parent_transform: Mat4,
    ) -> Result<(), FormatError> {
        self.node_at_depth(node_idx, parent_transform, 0)
    }

    pub(super) fn material(&self) -> Option<usize> {
        match self.material {
            SceneMaterial::Assigned(index) => Some(index),
            SceneMaterial::NoPrimitives | SceneMaterial::Unassigned => None,
        }
    }

    fn node_at_depth(
        &mut self,
        node_idx: usize,
        parent_transform: Mat4,
        depth: u32,
    ) -> Result<(), FormatError> {
        if depth >= MAX_NODE_DEPTH {
            return Err(malformed("node hierarchy is nested too deeply"));
        }
        self.visited.enter(node_idx)?;
        let node = self
            .doc
            .nodes
            .get(node_idx)
            .ok_or_else(|| malformed("node out of range"))?;
        let world_transform = parent_transform * node_transform(node)?;
        if !matrix_is_finite(world_transform) {
            return Err(malformed("node transform is not finite"));
        }
        if let Some(mesh_idx) = node.mesh {
            let mesh = self
                .doc
                .meshes
                .get(mesh_idx)
                .ok_or_else(|| malformed("mesh out of range"))?;
            for prim in &mesh.primitives {
                let material = prim
                    .material
                    .map_or(SceneMaterial::Unassigned, SceneMaterial::Assigned);
                if self.material != SceneMaterial::NoPrimitives && self.material != material {
                    return Err(malformed(
                        "multiple primitive materials cannot be represented by one mesh; export separate material meshes",
                    ));
                }
                self.material = material;
                emit_primitive(
                    self.doc,
                    prim,
                    world_transform,
                    self.bin_chunk,
                    self.builder,
                )?;
            }
        }
        for &child_idx in &node.children {
            self.node_at_depth(child_idx, world_transform, depth + 1)?;
        }
        Ok(())
    }
}

/// Local transform from `matrix`, or from TRS. `matrix` wins when present.
fn node_transform(node: &schema::Node) -> Result<Mat4, FormatError> {
    if let Some(matrix) = &node.matrix {
        let cols: [f32; 16] = matrix
            .as_slice()
            .try_into()
            .map_err(|_| malformed("node matrix must have 16 elements"))?;
        if cols.iter().any(|value| !value.is_finite()) {
            return Err(malformed("node matrix must be finite"));
        }
        return Ok(Mat4::from_cols_array(&cols));
    }

    let translation_values = node.translation.unwrap_or([0.0, 0.0, 0.0]);
    if translation_values.iter().any(|value| !value.is_finite()) {
        return Err(malformed("node translation must be finite"));
    }
    let translation = Vec3::from_array(translation_values);
    let rotation = node.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let [x, y, z, w] = rotation.map(f64::from);
    let length_squared = x * x + y * y + z * z + w * w;
    if !length_squared.is_finite() {
        return Err(malformed("node rotation must be finite"));
    }
    let rotation = if length_squared > 0.0 {
        let inverse_length = length_squared.sqrt().recip();
        Quat::from_xyzw(
            (x * inverse_length) as f32,
            (y * inverse_length) as f32,
            (z * inverse_length) as f32,
            (w * inverse_length) as f32,
        )
        .normalize()
    } else {
        Quat::IDENTITY
    };
    let scale_values = node.scale.unwrap_or([1.0, 1.0, 1.0]);
    if scale_values.iter().any(|value| !value.is_finite()) {
        return Err(malformed("node scale must be finite"));
    }
    let scale = Vec3::from_array(scale_values);

    Ok(Mat4::from_scale_rotation_translation(
        scale,
        rotation,
        translation,
    ))
}

fn matrix_is_finite(matrix: Mat4) -> bool {
    matrix.to_cols_array().iter().all(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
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
                    1.0e40, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
                    1.0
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
}
