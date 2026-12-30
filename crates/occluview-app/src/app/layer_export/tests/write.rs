//! Export write tests: layer export output and scene immutability.

#![allow(
    clippy::expect_used,
    reason = "Layer export tests assert fixture setup and expected written bytes."
)]

use super::*;

/// A destination the dialog returned whole, so writing replaces what is there.
fn confirmed_target(path: &Path) -> ExportTarget {
    ExportTarget::from_dialog(path.to_path_buf(), MeshWriteFormat::StlBinary)
}

#[test]
fn write_layer_export_writes_requested_layer_without_mutating_scene() -> Result<()> {
    let scene = exportable_scene()?;
    let path = temp_file("ply");
    let request = LayerContextRequest {
        index: 0,
        layer_id: scene.meshes()[0].id(),
        action: LayerContextAction::ExportLayer,
    };

    let (_, report) = write_layer_export_to_path(
        &scene,
        request,
        &confirmed_target(&path),
        &LocaleManager::for_tests(),
    )?;

    assert_eq!(report.format, MeshWriteFormat::PlyBinaryLittleEndian);
    assert!(path.exists());
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    drop(std::fs::remove_file(path));
    Ok(())
}

#[test]
fn a_layer_with_unconfirmed_units_is_not_written() -> Result<()> {
    let mut layer = exportable_scene()?.meshes()[0]
        .clone()
        .with_import_units(UnitInterpretation::ambiguous_gltf());
    let request = LayerContextRequest {
        index: 0,
        layer_id: layer.id(),
        action: LayerContextAction::ExportLayer,
    };
    let path = temp_file("stl");
    let write = |layer: &SceneMesh| {
        let mut scene = Scene::new();
        scene.add(layer.clone());
        write_layer_export_to_path(
            &scene,
            request,
            &confirmed_target(&path),
            &LocaleManager::for_tests(),
        )
    };

    let error = write(&layer).expect_err("the size of the file would be unknown");
    assert!(format!("{error:#}").contains("units"), "{error:#}");
    assert!(!path.exists());

    assert!(layer.confirm_import_units(SourceUnit::Meters));
    write(&layer)?;
    let size = occluview_formats::dispatch::read_file(&path)?.bbox().size();
    drop(std::fs::remove_file(&path));
    assert_eq!(size, Vec3::new(1000.0, 1000.0, 0.0));
    Ok(())
}

#[test]
fn write_layer_export_rejects_stale_layer_identity() -> Result<()> {
    let scene = exportable_scene()?;
    let path = temp_file("ply");
    let request = LayerContextRequest {
        index: 0,
        layer_id: SceneMesh::new(Mesh::empty()).id(),
        action: LayerContextAction::ExportLayer,
    };

    let error = match write_layer_export_to_path(
        &scene,
        request,
        &confirmed_target(&path),
        &LocaleManager::for_tests(),
    ) {
        Ok(report) => {
            return Err(anyhow::anyhow!(
                "stale layer export unexpectedly succeeded: {report:?}"
            ));
        }
        Err(error) => error,
    };

    assert!(
        error
            .to_string()
            .contains("layer identity changed before export")
    );
    assert!(!path.exists());
    Ok(())
}

#[test]
fn write_layer_export_reports_a_missing_layer_at_the_largest_index_without_overflow() -> Result<()>
{
    let scene = exportable_scene()?;
    let request = LayerContextRequest {
        index: usize::MAX,
        layer_id: scene.meshes()[0].id(),
        action: LayerContextAction::ExportLayer,
    };

    let error = match write_layer_export_to_path(
        &scene,
        request,
        &confirmed_target(&temp_file("ply")),
        &LocaleManager::for_tests(),
    ) {
        Ok(report) => {
            return Err(anyhow::anyhow!(
                "missing layer export unexpectedly succeeded: {report:?}"
            ));
        }
        Err(error) => error,
    };

    let text = error.to_string();
    assert!(
        text.contains(&usize::MAX.to_string()) && text.contains("no longer available"),
        "the error should name the requested layer number and cause: {text}"
    );
    Ok(())
}

#[test]
fn write_layer_export_refuses_an_edited_mesh_without_triangles() -> Result<()> {
    let mut scene = exportable_scene()?;
    let layer_id = scene.meshes()[0].id();
    let selection = FaceSelection::new(vec![true]);
    let edit = delete_selected_faces_in_mesh(
        &scene.meshes()[0].mesh,
        &selection,
        MeshEditOptions::default(),
    )?;
    scene.meshes_mut()[0].mesh = Arc::new(edit.mesh);

    let path = temp_file("stl");
    let request = LayerContextRequest {
        index: 0,
        layer_id,
        action: LayerContextAction::ExportLayer,
    };

    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 0);
    let error = write_layer_export_to_path(
        &scene,
        request,
        &confirmed_target(&path),
        &LocaleManager::for_tests(),
    )
    .expect_err("an STL without triangles is refused");
    assert!(
        format!("{error:#}").contains("at least one triangle"),
        "the refusal names the cause: {error:#}"
    );
    assert!(!path.exists(), "a refused export leaves no file behind");
    Ok(())
}

#[test]
fn an_exported_layer_lands_on_disk_in_the_pose_the_operator_sees() -> Result<()> {
    for extension in ["ply", "stl", "obj"] {
        let mut scene = exportable_scene()?;
        // A drag composes onto the existing pose, so this is a turn and a shift.
        let pose = Affine3A::from_rotation_z(std::f32::consts::FRAC_PI_2)
            * Affine3A::from_translation(Vec3::new(7.0, -3.0, 11.0));
        scene.meshes_mut()[0].transform = pose;
        let expected: Vec<Vec3> = scene.meshes()[0]
            .mesh
            .vertices()
            .iter()
            .map(|vertex| pose.transform_point3(Vec3::from_array(vertex.position)))
            .collect();

        let path = temp_file(extension);
        let request = LayerContextRequest {
            index: 0,
            layer_id: scene.meshes()[0].id(),
            action: LayerContextAction::ExportLayer,
        };
        write_layer_export_to_path(
            &scene,
            request,
            &confirmed_target(&path),
            &LocaleManager::for_tests(),
        )?;

        let read_back = occluview_formats::dispatch::read_file(&path)
            .map_err(|error| anyhow::anyhow!("reading back {extension}: {error}"))?;
        drop(std::fs::remove_file(&path));

        assert_eq!(
            read_back.vertices().len(),
            expected.len(),
            "{extension}: vertex count changed on the way through disk"
        );
        for (slot, (vertex, want)) in read_back.vertices().iter().zip(&expected).enumerate() {
            let got = Vec3::from_array(vertex.position);
            assert!(
                (got - *want).length() < 1e-3,
                "{extension}: vertex {slot} came back at {got:?}, not the posed {want:?}; \
                     the operator's alignment was thrown away"
            );
        }
    }
    Ok(())
}

#[test]
fn the_export_reports_whether_the_scan_had_been_moved() -> Result<()> {
    let mut scene = exportable_scene()?;
    let request = LayerContextRequest {
        index: 0,
        layer_id: scene.meshes()[0].id(),
        action: LayerContextAction::ExportLayer,
    };
    assert!(
        !moved_from_source(&scene, request),
        "a freshly loaded scan sits where its file put it"
    );

    scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(0.0, 0.0, 4.0));
    assert!(moved_from_source(&scene, request));

    let mut missing_index = request;
    missing_index.index = 9;
    assert!(
        !moved_from_source(&scene, missing_index),
        "a layer that is not there cannot be reported as moved"
    );
    Ok(())
}

#[test]
fn an_extension_added_after_the_dialog_never_replaces_a_file() -> Result<()> {
    let directory = temp_file("dir");
    std::fs::create_dir_all(&directory)?;
    let existing = directory.join("scan.stl");
    std::fs::write(&existing, b"keep me")?;
    // The dialog may have asked about this one and been told to replace it; it is another file.
    let other = directory.join("scan");
    std::fs::write(&other, b"not a mesh")?;
    let mesh = (*exportable_scene()?.meshes()[0].mesh).clone();
    let format = MeshWriteFormat::StlBinary;

    // The dialog confirmed "scan", which did not exist; ".stl" is added after it.
    let target = ExportTarget::from_dialog(directory.join("scan"), format);
    let (written, _) = target.write(&mesh, format, &LocaleManager::for_tests())?;
    assert_eq!(std::fs::read(&existing)?, b"keep me");
    assert_eq!(written, directory.join("scan (2).stl"));
    assert_eq!(std::fs::read(&other)?, b"not a mesh");

    // The dialog asked about a name it returned whole, so that one is replaced.
    let confirmed = ExportTarget::from_dialog(existing.clone(), format);
    let (written, _) = confirmed.write(&mesh, format, &LocaleManager::for_tests())?;
    assert_eq!(written, existing);
    assert_ne!(std::fs::read(&existing)?, b"keep me");

    drop(std::fs::remove_dir_all(directory));
    Ok(())
}
