//! Transfer record ordering and post-transfer tool resync.

#![allow(
    clippy::expect_used,
    reason = "Tests assert prepared fixture scenes and transfer records exist."
)]

use std::sync::Arc;

use eframe::egui;

use occluview_core::test_support::simple_triangle_mesh;
use occluview_core::{Mesh, Scene, SceneMesh};

use crate::align::state::AlignOverlay;
use crate::app::OccluViewApp;
use crate::app::workspace::commands::{LayerIds, SplitSide, TransferDestination};

use super::reserved_destination;

#[test]
fn transfer_drops_the_alignment_marks_overlay() {
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let source = app.workspace.scenes[0].key;
    let moving = SceneMesh::new(Arc::new(simple_triangle_mesh(None).expect("valid mesh")));
    let fixed = SceneMesh::new(Arc::new(simple_triangle_mesh(None).expect("valid mesh")));
    let moving_id = moving.id();
    let fixed_id = fixed.id();
    let mut scene = Scene::new();
    scene.add(fixed);
    scene.add(moving);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[moving_id, fixed_id]);
    {
        let mut context = app.scene_context(source).expect("source scene");
        let colors = vec![[7, 8, 9, 255]; 3];
        assert!(
            context.attach_overlay_colors(moving_id, colors.clone(), AlignOverlay::Marks),
            "the moving layer must accept the marks overlay"
        );
        assert!(
            context.attach_overlay_colors(fixed_id, colors, AlignOverlay::Marks),
            "the fixed layer must accept the marks overlay"
        );
    }

    let (destination, pane) = reserved_destination(&mut app);
    app.transfer_layers(
        source,
        TransferDestination::CreateBeside {
            scene: destination,
            pane,
            side: SplitSide::Right,
        },
        LayerIds::one(moving_id),
    )
    .unwrap();

    let source_scene = &app.workspace.scenes[0];
    assert_eq!(
        source_scene.tools.align.overlay,
        AlignOverlay::Nothing,
        "clearing every exclusion mark drops the mark overlay with them"
    );
    assert!(
        source_scene.tools.align.overlay_colors.is_empty(),
        "dropping the mark overlay must release the retained colour arrays"
    );
    assert!(
        source_scene
            .document
            .scene
            .as_ref()
            .expect("source scene still open")
            .meshes()
            .iter()
            .all(|entry| entry.overlay_colors().is_none()),
        "the remaining fixed scan must not keep the cleared mark colours"
    );
    assert!(source_scene.tools.align.tool.moving_layer().is_none());
}

#[test]
fn transfer_keeps_the_requested_layer_order() {
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let source = app.workspace.scenes[0].key;
    let first = SceneMesh::new(Arc::new(Mesh::empty()));
    let second = SceneMesh::new(Arc::new(Mesh::empty()));
    let first_id = first.id();
    let second_id = second.id();
    let mut scene = Scene::new();
    scene.add(first);
    scene.add(second);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let (destination, pane) = reserved_destination(&mut app);

    app.transfer_layers(
        source,
        TransferDestination::CreateBeside {
            scene: destination,
            pane,
            side: SplitSide::Right,
        },
        LayerIds::many(vec![second_id, first_id]),
    )
    .unwrap();

    let moved_order = app.workspace.scenes[1]
        .document
        .scene
        .as_ref()
        .expect("destination scene")
        .meshes()
        .iter()
        .map(SceneMesh::id)
        .collect::<Vec<_>>();
    assert_eq!(
        moved_order,
        vec![second_id, first_id],
        "LayerIds is an ordered list; the destination must receive the layers in that order"
    );
}
