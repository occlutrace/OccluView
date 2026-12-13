use super::error::malformed;
use super::schema;
use super::primitive::emit_primitive;
use crate::error::FormatError;
use glam::{Mat4, Quat, Vec3};
use occluview_core::MeshBuilder;

/// Nodes already entered by this traversal. glTF requires a strict tree and
/// nothing enforces it, so refusing a second entry bounds cycles and diamonds.
pub(super) struct VisitedNodes(Vec<bool>);

/// Maximum node-hierarchy depth, root at level 0. [`VisitedNodes`] bounds
/// revisits, not depth: a long chain is still a strict tree, and the resulting
/// stack overflow is uncatchable.
pub(super) const MAX_NODE_DEPTH: u32 = 256;

impl VisitedNodes {
    pub(super) fn for_document(doc: &schema::Document) -> Self {
        Self(vec![false; doc.nodes.len()])
    }

    /// Mark `node_idx` as entered; a revisit is malformed.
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

/// Material index of the first primitive under `node_idx`, depth-first. Bounded
/// by [`MAX_NODE_DEPTH`]; marks nodes in `visited`.
pub(super) fn first_primitive_material(
    doc: &schema::Document,
    node_idx: usize,
    visited: &mut VisitedNodes,
) -> Option<usize> {
    search_primitive_material(doc, node_idx, visited, 0)
}

fn search_primitive_material(
    doc: &schema::Document,
    node_idx: usize,
    visited: &mut VisitedNodes,
    depth: u32,
) -> Option<usize> {
    // This traversal is independent of the walk and stops at the bound itself.
    if depth >= MAX_NODE_DEPTH {
        return None;
    }
    visited.enter(node_idx).ok()?;
    let node = doc.nodes.get(node_idx)?;
    // A node without a material is not the same as no material anywhere; keep
    // searching.
    if let Some(material) = node
        .mesh
        .and_then(|mesh_idx| doc.meshes.get(mesh_idx))
        .and_then(|mesh| mesh.primitives.first())
        .and_then(|primitive| primitive.material)
    {
        return Some(material);
    }
    for &child_idx in &node.children {
        if let Some(material) = search_primitive_material(doc, child_idx, visited, depth + 1) {
            return Some(material);
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SceneMaterial {
    NoPrimitives,
    Unassigned,
    Assigned(usize),
}

/// One traversal of a document: visit set, builder and material state. The
/// visit set spans every root.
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

    /// Emit `node_idx` and everything under it, placed by `parent_transform`.
    pub(super) fn emit_node(
        &mut self,
        node_idx: usize,
        parent_transform: Mat4,
    ) -> Result<(), FormatError> {
        self.node_at_depth(node_idx, parent_transform, 0)
    }

    /// Recursive body of `node`; `depth` is the level of `node_idx`.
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
                    return Err(malformed("multiple primitive materials cannot be represented by one mesh; export separate material meshes"));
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
        return Ok(Mat4::from_cols_array(&cols));
    }

    let translation = Vec3::from_array(node.translation.unwrap_or([0.0, 0.0, 0.0]));
    let rotation = node.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let rotation = {
        let quat = Quat::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3]);
        if quat.length_squared() > 0.0 {
            quat.normalize()
        } else {
            Quat::IDENTITY
        }
    };
    let scale = Vec3::from_array(node.scale.unwrap_or([1.0, 1.0, 1.0]));

    Ok(Mat4::from_scale_rotation_translation(
        scale,
        rotation,
        translation,
    ))
}
