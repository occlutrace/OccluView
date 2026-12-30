//! Reads the selected glTF 2.0 scene into a static mesh, attaching its first resolved texture.
//! Required extensions, sparse accessors, animation, skinning and morph targets are refused.

use glam::Mat4;
use occluview_core::{Mesh, MeshBuilder};

use super::error::malformed;
use super::scene::SceneWalk;
use super::schema;
use super::texture::resolve_material_texture;
use crate::error::FormatError;

/// Read the default scene into a mesh.
pub(super) fn read_doc(
    doc: &schema::Document,
    bin_chunk: &[u8],
    file_len: usize,
) -> Result<Mesh, FormatError> {
    if doc.asset.version != "2.0" {
        return Err(malformed("unsupported glTF asset version (only 2.0)"));
    }
    if !doc.extensions_required.is_empty() {
        return Err(malformed("required glTF extensions are unsupported"));
    }
    if doc
        .accessors
        .iter()
        .any(|accessor| accessor.sparse.is_some())
    {
        return Err(malformed(
            "sparse accessors are unsupported; replacements cannot be discarded",
        ));
    }
    if !doc.animations.is_empty()
        || doc.nodes.iter().any(|node| node.skin.is_some())
        || doc.meshes.iter().any(|mesh| {
            mesh.primitives
                .iter()
                .any(|primitive| !primitive.targets.is_empty())
        })
    {
        return Err(malformed(
            "animated, skinned and morph-target geometry is unsupported by the static mesh reader",
        ));
    }
    // A document without a `scene` index selects scene 0.
    let scene_idx = doc.scene.unwrap_or(0);
    let scene = doc
        .scenes
        .get(scene_idx)
        .ok_or_else(|| malformed("scene out of range"))?;
    // glTF declares meters; the positions are kept as written until the operator confirms.
    let mut builder = MeshBuilder::new()
        .with_millimeters_per_unit(1000.0)
        .with_name("glTF")
        // Nodes may instance one mesh, so the budget follows the whole file, whose JSON names every
        // instance, and not the shared BIN chunk alone.
        .from_input_of(file_len);
    let first_material = {
        let mut walk = SceneWalk::new(doc, bin_chunk, &mut builder);
        for &node_idx in &scene.nodes {
            walk.emit_node(node_idx, Mat4::IDENTITY)?;
        }
        walk.material()
    };
    let mut mesh = builder.build().map_err(FormatError::Core)?;
    if let Some(mat_idx) = first_material
        && let Some(tex) = resolve_material_texture(doc, mat_idx, bin_chunk)?
    {
        mesh.set_texture(tex);
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests;
