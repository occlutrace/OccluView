//! Scene export tests: merged scene meshes, texture visibility, and retrying layer writes.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "Scene export tests assert fixture setup and expected outcomes."
)]

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use glam::Vec3;
use occluview_core::{
    Mesh, MeshBuilder, MeshKind, MeshTexture, Scene, SceneMesh, UnitInterpretation, Vertex,
};
use occluview_formats::write::MeshWriteFormat;

use super::{
    LayerExportRetry, SceneMergeError, merge_drops_visible_texture, merged_scene_mesh,
    write_layer_export_new_with_retry,
};
use crate::app::SceneContext;
use crate::app::test_support::test_app;
use crate::i18n::message_id;
use crate::layer_actions::{LayerContextAction, LayerContextRequest};

fn v(x: f32, y: f32, z: f32) -> Vertex {
    Vertex::at(Vec3::new(x, y, z))
}

fn exportable_scene() -> Result<Scene> {
    let mesh = Mesh::new(
        Some("scan".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )?;
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    Ok(scene)
}

#[test]
fn a_scene_export_merges_visible_layers_in_their_poses() -> Result<()> {
    let mut scene = exportable_scene()?;
    let copy = scene.meshes()[0].mesh.clone();
    let single = scene.meshes()[0].mesh.vertices().len();
    scene.add(
        SceneMesh::new(copy)
            .with_transform(glam::Affine3A::from_translation(Vec3::new(100.0, 0.0, 0.0))),
    );

    let merged = merged_scene_mesh(&scene)
        .expect("scene merge")
        .expect("two visible layers merge");

    assert_eq!(merged.vertices().len(), single * 2);
    assert_eq!(
        merged.indices().len(),
        scene.meshes()[0].mesh.indices().len() * 2
    );
    let far = merged
        .vertices()
        .iter()
        .filter(|vertex| vertex.position[0] > 50.0)
        .count();
    assert_eq!(far, single, "the second layer must land in its own pose");
    Ok(())
}

#[test]
fn a_scene_export_rejects_mixed_triangle_and_point_cloud_layers() -> Result<()> {
    let mut scene = exportable_scene()?;
    scene.add(SceneMesh::new(Mesh::point_cloud(
        Some("cloud".into()),
        vec![v(4.0, 5.0, 6.0)],
    )));

    assert!(matches!(
        merged_scene_mesh(&scene),
        Err(SceneMergeError::MixedGeometryKinds)
    ));
    Ok(())
}

#[test]
fn unconfirmed_units_stop_a_scene_export() -> Result<()> {
    let mut scene = exportable_scene()?;
    let gltf = exportable_scene()?.meshes()[0]
        .clone()
        .with_import_units(UnitInterpretation::ambiguous_gltf());
    scene.add(gltf);
    let refused = Err(SceneMergeError::UnconfirmedUnits);
    assert_eq!(merged_scene_mesh(&scene).map(drop), refused);

    scene.meshes_mut()[0].visible = false;
    assert_eq!(merged_scene_mesh(&scene).map(drop), refused, "a lone layer");

    scene.meshes_mut()[0].visible = true;
    scene.meshes_mut()[1].visible = false;
    assert!(
        merged_scene_mesh(&scene).is_ok(),
        "a hidden layer is not written"
    );
    Ok(())
}

#[test]
fn every_save_command_asks_for_the_units_first() -> Result<()> {
    let layer = exportable_scene()?.meshes()[0]
        .clone()
        .with_import_units(UnitInterpretation::ambiguous_gltf());
    let request = LayerContextRequest {
        index: 0,
        layer_id: layer.id(),
        action: LayerContextAction::ExportLayer,
    };
    let mut scene = Scene::new();
    scene.add(layer);
    let commands: [fn(&mut SceneContext<'_>, LayerContextRequest); 3] = [
        |context, _| context.save_scene_dialog(),
        |context, _| context.save_each_layer_dialog(),
        |context, request| {
            let scene = context.document.scene.clone().expect("scene");
            assert!(!context.save_layer_export_dialog(&scene, &[], request));
        },
    ];
    for command in commands {
        let mut app = test_app("export-unconfirmed-units");
        let mut context = app.active_context().expect("live scene");
        context.document.scene = Some(Arc::new(scene.clone()));
        command(&mut context, request);
        let reason = context
            .ui
            .locale
            .tr(message_id!("export-units-unconfirmed"));
        let error = context.ui.app_error.as_ref().expect("a refusal");
        assert!(error.summary.contains(&reason), "{}", error.summary);
    }
    Ok(())
}

#[test]
fn merging_point_cloud_layers_keeps_a_point_cloud_with_every_vertex() {
    let mesh = Mesh::point_cloud(Some("points".to_owned()), vec![v(1.0, 0.0, 0.0)]);
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh.clone()));
    scene.add(
        SceneMesh::new(mesh)
            .with_transform(glam::Affine3A::from_translation(Vec3::new(0.0, 2.0, 0.0))),
    );

    let merged = merged_scene_mesh(&scene)
        .expect("scene merge")
        .expect("two visible point clouds merge");

    assert_eq!(merged.kind(), MeshKind::PointCloud);
    assert_eq!(merged.vertices().len(), 2);
    assert!(merged.indices().is_empty());
    assert!(
        merged.vertices().iter().any(
            |vertex| vertex.position.map(f32::to_bits) == [1.0_f32, 2.0, 0.0].map(f32::to_bits)
        ),
        "the posed point must keep its transformed position"
    );
}

#[test]
fn merged_indices_are_offset_so_the_second_layer_keeps_its_own_triangles() -> Result<()> {
    let mut scene = exportable_scene()?;
    let copy = scene.meshes()[0].mesh.clone();
    let single = u32::try_from(scene.meshes()[0].mesh.vertices().len())?;
    scene.add(SceneMesh::new(copy));

    let merged = merged_scene_mesh(&scene)
        .expect("scene merge")
        .expect("two visible layers merge");

    let tail = &merged.indices()[3..];
    assert!(
        tail.iter().all(|index| *index >= single),
        "the second layer's triangles must not reference the first layer's vertices"
    );
    Ok(())
}

#[test]
fn a_hidden_layer_is_left_out_of_the_scene_export() -> Result<()> {
    let mut scene = exportable_scene()?;
    let copy = scene.meshes()[0].mesh.clone();
    let single = scene.meshes()[0].mesh.vertices().len();
    scene.add(SceneMesh::new(copy));
    scene.meshes_mut()[1].visible = false;

    let merged = merged_scene_mesh(&scene)
        .expect("scene merge")
        .expect("one visible layer still merges");

    assert_eq!(merged.vertices().len(), single);
    Ok(())
}

#[test]
fn an_empty_or_all_hidden_scene_merges_to_nothing() -> Result<()> {
    let mut scene = exportable_scene()?;
    scene.meshes_mut()[0].visible = false;
    assert!(merged_scene_mesh(&scene).expect("scene merge").is_none());
    assert!(
        merged_scene_mesh(&Scene::new())
            .expect("scene merge")
            .is_none()
    );
    Ok(())
}

#[test]
fn a_batch_collision_retries_with_a_new_file_without_overwriting() -> Result<()> {
    let directory = std::env::temp_dir().join(format!(
        "occluview-batch-collision-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    std::fs::create_dir(&directory)?;
    let initial = directory.join("scan.stl");
    std::fs::write(&initial, b"previous export")?;
    let scene = exportable_scene()?;

    let locale = crate::i18n::LocaleManager::for_tests();
    let (written, _) = write_layer_export_new_with_retry(LayerExportRetry {
        initial_path: &initial,
        directory: &directory,
        stem: "scan",
        format: MeshWriteFormat::StlBinary,
        entry: &scene.meshes()[0],
        locale: &locale,
    })?;

    assert_eq!(written, directory.join("scan (2).stl"));
    assert_eq!(std::fs::read(&initial)?, b"previous export");
    std::fs::remove_dir_all(directory)?;
    Ok(())
}

#[test]
fn a_collision_after_a_numbered_name_advances_past_that_suffix() -> Result<()> {
    let directory = std::env::temp_dir().join(format!(
        "occluview-batch-numbered-collision-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    std::fs::create_dir(&directory)?;
    let taken = directory.join("scan (2).stl");
    std::fs::write(&taken, b"previous export")?;
    let scene = exportable_scene()?;
    let locale = crate::i18n::LocaleManager::for_tests();

    let (written, _) = write_layer_export_new_with_retry(LayerExportRetry {
        initial_path: &taken,
        directory: &directory,
        stem: "scan",
        format: MeshWriteFormat::StlBinary,
        entry: &scene.meshes()[0],
        locale: &locale,
    })?;

    assert_eq!(written, directory.join("scan (3).stl"));
    assert_eq!(std::fs::read(&taken)?, b"previous export");
    std::fs::remove_dir_all(directory)?;
    Ok(())
}

#[test]
fn a_single_visible_textured_layer_keeps_its_texture() -> Result<()> {
    let mut mesh = Mesh::new(
        Some("scan".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )?;
    mesh.set_texture(MeshTexture::new(1, 1, vec![1, 2, 3, 255]));
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    assert!(
        !merge_drops_visible_texture(&scene),
        "a lone textured layer exports with its texture"
    );
    let kept = merged_scene_mesh(&scene)
        .expect("scene merge")
        .expect("one visible layer exports");
    assert!(
        kept.texture().is_some(),
        "a single visible layer export must keep its texture"
    );

    let copy = scene.meshes()[0].mesh.clone();
    scene.add(SceneMesh::new(copy));
    assert!(
        merge_drops_visible_texture(&scene),
        "merging two visible layers drops the texture"
    );
    scene.meshes_mut()[1].visible = false;
    assert!(
        !merge_drops_visible_texture(&scene),
        "a hidden textured layer must not trigger the texture warning"
    );
    Ok(())
}

#[test]
fn merged_scene_keeps_a_declared_uv_channel() -> Result<()> {
    let mut scene = Scene::new();
    for x in [0.0_f32, 10.0] {
        let mut builder = MeshBuilder::new().with_name("scan");
        for position in [
            Vec3::new(x, 0.0, 0.0),
            Vec3::new(x + 1.0, 0.0, 0.0),
            Vec3::new(x, 1.0, 0.0),
        ] {
            builder.push_vertex(Vertex::at(position));
        }
        builder.push_triangle(0, 1, 2);
        builder.mark_texture_coordinates();
        scene.add(SceneMesh::new(builder.build()?));
    }

    let merged = merged_scene_mesh(&scene)
        .expect("scene merge")
        .expect("two visible layers merge");

    assert!(
        merged.has_uvs(),
        "a merged scene must inherit the UV channel its visible layers declare, even when every coordinate is zero"
    );
    assert_eq!(
        crate::app::layer_export::format_for_mesh_payload(&merged),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a declared UV channel must keep the merged scene out of STL, which would drop it"
    );
    Ok(())
}
