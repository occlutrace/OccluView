//! Proof tests for `selection_batch` planning rules.

use glam::Vec3;

use occluview_core::{Mesh, MeshTexture, SceneMesh, Vertex};
use occluview_mesh_edit::FaceSelection;

use crate::layer_actions::LayerContextAction;

use super::{PlannedEdit, plan_layer_edit};

/// A textured mesh without UVs loses its texture when split, so the split copies
/// no texture bytes and must not be refused for texture budget.
#[test]
fn edit_budget_ignores_a_texture_without_uvs() {
    let Ok(mut mesh) = Mesh::new(
        Some("textured".into()),
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
            Vertex::at(Vec3::new(2.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(3.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(2.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2, 3, 4, 5],
    ) else {
        panic!("valid fixture mesh");
    };
    mesh.set_texture(MeshTexture::new(1, 1, vec![10, 20, 30, 255]));
    assert!(!mesh.has_uvs(), "fixture has no UV channel");
    let source = SceneMesh::new(mesh);
    let selection = FaceSelection::new(vec![true, false]);
    let mut texture_headroom = 0_u64;

    let planned = plan_layer_edit(
        &source,
        &selection,
        LayerContextAction::SeparateSelectedComponents,
        &mut texture_headroom,
    );

    let edit = match planned {
        Ok(Ok(edit)) => edit,
        Ok(Err(refusal)) => {
            panic!("split drops the texture, so headroom 0 must not refuse it: {refusal:?}")
        }
        Err(error) => panic!("planning must not error: {error:?}"),
    };
    let PlannedEdit::Separate {
        remainder,
        components,
        ..
    } = edit
    else {
        panic!("Separate must plan a Separate edit");
    };
    assert_eq!(components.len(), 1);
    assert!(components[0].texture().is_none());
    assert!(remainder.texture().is_none());
    assert_eq!(texture_headroom, 0);
}
