use super::error::malformed;
use super::schema;
use super::scene::{first_primitive_material, SceneWalk, VisitedNodes};
use super::texture::resolve_material_texture;
use crate::error::FormatError;
use glam::Mat4;
use occluview_core::{Mesh, MeshBuilder};

/// Build a mesh from a parsed document: refuse unsupported features, walk the
/// default scene, then attach the first primitive's material texture.
pub(super) fn read_doc(doc: &schema::Document, bin_chunk: &[u8]) -> Result<Mesh, FormatError> {
    if !doc.extensions_required.is_empty() {
        return Err(malformed(&format!(
            "required glTF extensions are unsupported: {}",
            doc.extensions_required.join(", ")
        )));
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
    let mut builder = MeshBuilder::new()
        .with_name("glTF")
        .from_input_of(bin_chunk.len());
    // First primitive's material; the texture is resolved after the build.
    let mut first_material: Option<usize> = None;
    {
        let mut walk = SceneWalk::new(doc, bin_chunk, &mut builder);
        // Shared across roots so a document with no material is scanned once.
        let mut material_visited = VisitedNodes::for_document(doc);
        for &node_idx in &scene.nodes {
            walk.emit_node(node_idx, Mat4::IDENTITY)?;
            if first_material.is_none() {
                first_material = first_primitive_material(doc, node_idx, &mut material_visited);
            }
        }
    }
    let mut mesh = builder.build().map_err(FormatError::Core)?;
    // If the first primitive references a textured material, decode + attach.
    if let Some(mat_idx) = first_material {
        if let Some(tex) = resolve_material_texture(doc, mat_idx, bin_chunk)? {
            mesh.set_texture(tex);
        }
    }
    Ok(mesh)
}
