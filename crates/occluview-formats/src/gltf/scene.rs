use super::error::malformed;
use super::schema;
use super::primitive::emit_primitive;
use crate::error::FormatError;
use glam::{Mat4, Quat, Vec3};
use occluview_core::MeshBuilder;

/// Nodes already entered by this traversal.
///
/// glTF requires a strict tree (one parent, no cycles), but nothing enforces
/// it and `children` is attacker-controlled, so a self-listing or mutually
/// listing pair recurses until the stack overflows: a guard-page fault, not a
/// panic, so the `catch_unwind` barriers around the COM entry points cannot
/// intercept it. `.glb` is registered machine-wide for thumbnails and preview,
/// so one crafted file in a folder ends Explorer and every thumbnail around it.
/// Refusing a second entry also bounds diamonds, where shared children multiply with depth.
pub(super) struct VisitedNodes(Vec<bool>);

/// Maximum node-hierarchy depth, root at level 0.
///
/// [`VisitedNodes`] bounds revisits, not depth: a chain `0 -> 1 -> 2 -> ...` is
/// a strict tree that passes the check and recurses once per link, so a 1.2 MB
/// file of 60000 chained nodes aborts the CLI and 139 KB overflows the 2 MiB
/// stack the viewer parses on; the overflow is uncatchable.
///
/// 256 nodes may sit on one chain and the 257th is refused; real exports nest
/// a handful of levels; a 1600-byte unoptimised frame puts the worst near 400 KiB.
pub(super) const MAX_NODE_DEPTH: u32 = 256;

impl VisitedNodes {
    pub(super) fn for_document(doc: &schema::Document) -> Self {
        Self(vec![false; doc.nodes.len()])
    }

    /// Mark `node_idx` as entered, or report the document as malformed if it
    /// was entered before.
    fn enter(&mut self, node_idx: usize) -> Result<(), FormatError> {
        match self.0.get_mut(node_idx) {
            Some(seen) if *seen => Err(malformed("node graph is cyclic or shares a child node")),
            Some(seen) => {
                *seen = true;
                Ok(())
            }
            // Out of range is left to the lookup that follows; the caller
            // reports its own error.
            None => Ok(()),
        }
    }
}

/// Material index of the first primitive under `node_idx`, depth-first.
///
/// Bounded by [`MAX_NODE_DEPTH`] and marks nodes in `visited`; `visited` spans
/// every root of one read.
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
    // Past the depth bound there is no material to report. The walk rejects
    // such a document outright; this traversal is independent of it and has to
    // stop on its own rather than trust the order the two are called in.
    if depth >= MAX_NODE_DEPTH {
        return None;
    }
    visited.enter(node_idx).ok()?;
    let node = doc.nodes.get(node_idx)?;
    // Every `?` here has to fall out of the lookup, not out of the function:
    // this node having no material is not the same as there being none. Ending
    // the search on a mesh with no primitives, or an out-of-range mesh index,
    // leaves the scan untextured with nothing said.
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

/// One traversal of a document: visit set, builder and material state.
///
/// The visit set spans every root; a node reached from two roots is as invalid
/// as a cycle.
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
