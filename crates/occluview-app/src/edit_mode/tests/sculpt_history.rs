//! Sculpt strokes keep only their changed rows, so a dense scan keeps a long undo history.
#![allow(
    clippy::cast_precision_loss,
    reason = "Test coordinates are made from small counts."
)]

use bytemuck::cast_slice;

use occluview_core::{Mesh, MeshDelta, SceneMesh, Vertex};

use super::super::*;

const SIDE: u32 = 200;
const STROKES: usize = 25;

/// A flat grid of `SIDE` by `SIDE` vertices.
fn grid() -> Mesh {
    let vertices = (0..SIDE * SIDE)
        .map(|id| Vertex::at(glam::Vec3::new((id % SIDE) as f32, (id / SIDE) as f32, 0.0)))
        .collect();
    let indices = (0..SIDE - 1)
        .flat_map(|y| (0..SIDE - 1).map(move |x| y * SIDE + x))
        .flat_map(|a| [a, a + 1, a + SIDE, a + SIDE, a + 1, a + SIDE + 1])
        .collect();
    Mesh::new(Some("grid".into()), vertices, indices).expect("grid")
}

fn rows(layer: &SceneMesh) -> &[u8] {
    cast_slice(layer.mesh.vertices())
}

#[test]
fn a_dense_layer_keeps_every_stroke_within_a_budget_far_smaller_than_its_copies() {
    let mut layer = SceneMesh::new(grid());
    // One copy of this mesh is several megabytes; the budget holds less than one.
    let budget = 1_000_000;
    assert!(layer.mesh.estimated_memory_bytes() > budget as u64);
    let mut controller = EditModeController::new(64, budget);
    let mut states = vec![layer.clone()];

    for stroke in 0..STROKES {
        let mut vertices = layer.mesh.vertices().to_vec();
        for vertex in &mut vertices[stroke * 500..stroke * 500 + 300] {
            vertex.position[2] += 1.0;
        }
        let sculpted = layer.with_mesh(
            layer
                .mesh
                .with_sculpted_vertices(vertices)
                .expect("same vertex count"),
        );
        let undo = MeshDelta::between(&sculpted.mesh, &layer.mesh);
        let token = controller
            .begin_sculpt_edit(&layer, undo, EditModeCommand::Sculpt)
            .expect("idle controller");
        assert_eq!(
            controller.finish_layer_edit_success(token),
            BusyFinish::Applied
        );
        layer = sculpted;
        states.push(layer.clone());
    }

    for state in states[..STROKES].iter().rev() {
        layer = controller
            .undo_last_layer_edit(&layer)
            .expect("every stroke stays undoable");
        assert_eq!(rows(&layer), rows(state));
        assert_eq!(layer.mesh.indices(), state.mesh.indices());
        assert_eq!(layer.mesh.geometry_id(), state.mesh.geometry_id());
    }
    assert_eq!(controller.undo_layer_id(), None);

    for state in &states[1..] {
        layer = controller
            .redo_last_layer_edit(&layer)
            .expect("every undone stroke can be redone");
        assert_eq!(rows(&layer), rows(state));
        assert_eq!(layer.mesh.geometry_id(), state.mesh.geometry_id());
    }
}
