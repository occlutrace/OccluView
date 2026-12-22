//! Unit-confirmed scan brush tests: millimeter dabs over a scaled moving layer.

use std::sync::Arc;

use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId, SourceUnit, UnitInterpretation};

use super::*;

fn moving_layer_mask(app: &OccluViewApp, moving_id: SceneMeshId) -> Vec<u8> {
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene");
    let entry = crate::app::align::layer_of(scene, moving_id).expect("the moving layer");
    let identity = crate::align::markings::MaskIdentity {
        geometry: entry.mesh.geometry_id(),
        vertex_count: entry.mesh.vertices().len(),
    };
    app.workspace.scenes[0]
        .tools
        .align
        .markings
        .mask_for(crate::align::markings::AlignSide::Moving, identity)
        .expect("the moving layer stores a mask")
        .iter()
        .copied()
        .collect()
}

/// Exclusion painting is defined in millimeters over the posed layer, so a scan whose
/// operator-confirmed units put a scale on its placement must still be paintable.
#[test]
fn a_brush_marks_a_unit_confirmed_scan() {
    let mesh = Mesh::new(
        Some("scaled".to_string()),
        vec![
            Vertex::at(Vec3::new(-0.01, -0.01, 0.0)),
            Vertex::at(Vec3::new(0.01, -0.01, 0.0)),
            Vertex::at(Vec3::new(0.0, 0.01, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle is a mesh");
    let mut moving = SceneMesh::new(mesh).with_import_units(UnitInterpretation::ambiguous_gltf());
    assert!(
        moving.confirm_import_units(SourceUnit::Meters),
        "fixture: meters are an operator-confirmable unit"
    );
    assert!(
        (moving.import_units().scale_to_mm - 1000.0).abs() < f32::EPSILON,
        "fixture: metres are 1000 mm per unit"
    );
    let moving_id = moving.id();
    let mut scene = Scene::new();
    scene.add(moving);
    let fixed_id = push_named_layer(&mut scene, "fixed", 5.0);
    let camera = crate::viewer::home_camera_for_scene(&scene);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let (pointer, _) = crate::viewer::project_world_to_viewport(&camera, screen, Vec3::ZERO)
        .expect("the world origin projects into the viewport");

    let mut app = test_app("align-brush-unit-confirmed");
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].render.camera = Some(camera);

    // The layer's world triangle is (-10,-10,0), (10,-10,0), (0,10,0) in mm. A 12 mm dab
    // centred on the origin covers vertex 2 at 10 mm and misses vertices 0 and 1 at 14.14 mm.
    let painted = {
        let snapshot = app.workspace.scenes[0]
            .document
            .scene
            .clone()
            .expect("a scene");
        let mut context = app.active_context().expect("live test scene");
        context.tools.align.tool.arm();
        context.tools.align.tool.imply_pair(&[moving_id, fixed_id]);
        let painted = context.apply_align_brush_dabs(super::super::AlignBrushDab {
            camera: &camera,
            scene: snapshot.as_ref(),
            viewport_rect: screen,
            pointer,
            radius_mm: 12.0,
            erases: false,
        });
        drop(snapshot);
        painted
    };
    assert!(
        painted.is_some_and(|layers| layers.iter().any(|(layer, side)| {
            *layer == moving_id && *side == crate::align::markings::AlignSide::Moving
        })),
        "a 12 mm dab on the unit-confirmed moving scan must paint that scan"
    );
    let mask = moving_layer_mask(&app, moving_id);
    assert_eq!(
        mask,
        vec![
            occluview_align::INCLUDED,
            occluview_align::INCLUDED,
            occluview_align::EXCLUDED,
        ],
        "the origin dab excludes the 10 mm vertex and keeps the 14.14 mm pair"
    );

    app.active_context()
        .expect("live test scene")
        .apply_align_mask_command(crate::align::markings::MaskCommand::FitNowhere);
    let masked = moving_layer_mask(&app, moving_id);
    assert!(
        masked
            .iter()
            .all(|value| *value == occluview_align::EXCLUDED),
        "FitNowhere excludes every vertex of the unit-confirmed moving scan"
    );
}
