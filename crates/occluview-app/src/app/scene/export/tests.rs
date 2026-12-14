#![allow(clippy::expect_used, clippy::panic)]

use super::{
    merged_scene_mesh, scene_export_format, unique_layer_export_paths,
    write_layer_export_new_with_retry, SceneMergeError,
};
use anyhow::Result;
use glam::Vec3;
use occluview_core::{Mesh, MeshTexture, Scene, SceneMesh, Vertex};
use occluview_formats::write::MeshWriteFormat;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn a_merged_scene_takes_the_format_its_geometry_and_payload_can_be_written_as() {
    let triangle = Mesh::new(
        Some("arch".to_owned()),
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle mesh");
    let cloud = Mesh::point_cloud(Some("points".to_owned()), vec![Vertex::at(Vec3::ZERO)]);

    assert_eq!(
        scene_export_format(&triangle),
        MeshWriteFormat::StlBinary,
        "a merged geometry-only triangle scene is written as STL"
    );
    assert_eq!(
        scene_export_format(&cloud),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a merged point cloud cannot be written as STL, so it clamps to PLY"
    );

    let mut textured = triangle;
    textured.set_texture(MeshTexture::new(1, 1, vec![1, 2, 3, 255]));
    assert_eq!(
        scene_export_format(&textured),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a merged scene with colour keeps it in PLY instead of losing it in STL"
    );
}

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
    assert!(merged_scene_mesh(&Scene::new())
        .expect("scene merge")
        .is_none());
    Ok(())
}

#[test]
fn two_layers_with_the_same_file_name_get_two_files() {
    let layers = vec![
        ("upper".to_owned(), MeshWriteFormat::StlBinary),
        ("upper".to_owned(), MeshWriteFormat::StlBinary),
        ("lower".to_owned(), MeshWriteFormat::StlBinary),
    ];

    let destinations = unique_layer_export_paths(Path::new("/case"), &layers);

    assert_eq!(destinations.len(), 3);
    assert_eq!(destinations[0], Path::new("/case/upper.stl"));
    assert_eq!(destinations[1], Path::new("/case/upper (2).stl"));
    assert_eq!(destinations[2], Path::new("/case/lower.stl"));
}

#[test]
fn every_destination_in_a_batch_is_distinct() {
    let layers: Vec<(String, MeshWriteFormat)> = (0..6)
        .map(|_| ("scan".to_owned(), MeshWriteFormat::PlyBinaryLittleEndian))
        .collect();

    let destinations = unique_layer_export_paths(Path::new("/case"), &layers);

    let mut seen = std::collections::HashSet::new();
    for path in &destinations {
        assert!(
            seen.insert(path.clone()),
            "batch export produced a duplicate destination: {}",
            path.display()
        );
    }
    assert_eq!(destinations.len(), layers.len());
}

#[test]
fn a_name_that_differs_only_in_case_still_counts_as_taken() {
    let layers = vec![
        ("Upper".to_owned(), MeshWriteFormat::StlBinary),
        ("upper".to_owned(), MeshWriteFormat::StlBinary),
    ];

    let destinations = unique_layer_export_paths(Path::new("/case"), &layers);

    assert_eq!(destinations[0], Path::new("/case/Upper.stl"));
    assert_eq!(destinations[1], Path::new("/case/upper (2).stl"));
}

#[test]
fn a_file_already_in_the_directory_is_not_overwritten() {
    let directory =
        std::env::temp_dir().join(format!("occluview-export-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("create the test directory");
    std::fs::write(directory.join("upper.stl"), b"previous export")
        .expect("write the previous export");

    let layers = vec![("upper".to_owned(), MeshWriteFormat::StlBinary)];
    let destinations = unique_layer_export_paths(&directory, &layers);

    assert_eq!(
        destinations[0],
        directory.join("upper (2).stl"),
        "the export already in the folder must survive the next one"
    );

    std::fs::write(directory.join("Lower.stl"), b"previous export")
        .expect("write the previous export");
    let layers = vec![("lower".to_owned(), MeshWriteFormat::StlBinary)];
    let destinations = unique_layer_export_paths(&directory, &layers);
    assert_eq!(destinations[0], directory.join("lower (2).stl"));

    std::fs::remove_dir_all(&directory).ok();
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

    let (written, _) = write_layer_export_new_with_retry(
        &initial,
        &directory,
        "scan",
        MeshWriteFormat::StlBinary,
        &scene.meshes()[0],
    )?;

    assert_eq!(written, directory.join("scan (2).stl"));
    assert_eq!(std::fs::read(&initial)?, b"previous export");
    std::fs::remove_dir_all(directory)?;
    Ok(())
}

#[test]
fn the_same_stem_in_two_formats_needs_no_suffix() {
    let layers = vec![
        ("scan".to_owned(), MeshWriteFormat::StlBinary),
        ("scan".to_owned(), MeshWriteFormat::PlyBinaryLittleEndian),
    ];

    let destinations = unique_layer_export_paths(Path::new("/case"), &layers);

    assert_eq!(destinations[0], Path::new("/case/scan.stl"));
    assert_eq!(destinations[1], Path::new("/case/scan.ply"));
}
