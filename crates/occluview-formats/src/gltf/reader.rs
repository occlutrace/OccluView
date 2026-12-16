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
pub(super) fn read_doc(doc: &schema::Document, bin_chunk: &[u8]) -> Result<Mesh, FormatError> {
    if doc.asset.version != "2.0" {
        return Err(malformed(&format!(
            "unsupported glTF asset version {:?} (only 2.0)",
            doc.asset.version
        )));
    }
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
mod tests {
    use super::*;

    #[test]
    fn unsupported_or_missing_asset_version_is_refused() {
        for version in [Some("1.0"), None] {
            let mut json = serde_json::json!({ "scenes": [{}] });
            if let Some(version) = version {
                json["asset"] = serde_json::json!({ "version": version });
            }
            let doc: schema::Document = serde_json::from_value(json).expect("document with scenes");
            let error = read_doc(&doc, &[]).expect_err("only glTF 2.0 asset.version is read");
            assert!(error.to_string().contains("asset version"), "{error}");
        }
    }

    #[test]
    fn a_missing_or_out_of_range_scene_is_refused() {
        for json in [
            serde_json::json!({ "asset": { "version": "2.0" }, "scenes": [] }),
            serde_json::json!({ "asset": { "version": "2.0" }, "scenes": [{}], "scene": 1 }),
        ] {
            let doc: schema::Document =
                serde_json::from_value(json).expect("document with a bad scene index");
            let error = read_doc(&doc, &[]).expect_err("the selected scene does not exist");
            assert!(error.to_string().contains("scene out of range"), "{error}");
        }
    }
}
