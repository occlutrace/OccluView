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
mod tests;
