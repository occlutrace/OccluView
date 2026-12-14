#![allow(clippy::expect_used)]

use super::*;

#[test]
fn write_layer_export_writes_requested_layer_without_mutating_scene() -> Result<()> {
    let scene = exportable_scene()?;
    let path = temp_file("ply");
    let request = LayerContextRequest {
        index: 0,
        layer_id: scene.meshes()[0].id(),
        action: LayerContextAction::ExportLayer,
    };

    let report = write_layer_export_to_path(&scene, request, &path)?;

    assert_eq!(report.format, MeshWriteFormat::PlyBinaryLittleEndian);
    assert!(path.exists());
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    let _ = std::fs::remove_file(path);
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

    let error = match write_layer_export_to_path(&scene, request, &path) {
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
fn write_layer_export_uses_current_edited_mesh_snapshot() -> Result<()> {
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

    let report = write_layer_export_to_path(&scene, request, &path)?;

    assert_eq!(report.format, MeshWriteFormat::StlBinary);
    assert!(path.exists());
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 0);
    let bytes = std::fs::read(&path)?;
    assert!(bytes.len() >= 84, "binary stl header should exist");
    let Ok(count_bytes) = <[u8; 4]>::try_from(&bytes[80..84]) else {
        return Err(anyhow::anyhow!("could not read binary stl triangle count"));
    };
    let triangle_count = u32::from_le_bytes(count_bytes);
    assert_eq!(triangle_count, 0);
    let _ = std::fs::remove_file(path);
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
        write_layer_export_to_path(&scene, request, &path)?;

        let read_back = occluview_formats::read_file(&path)
            .map_err(|error| anyhow::anyhow!("reading back {extension}: {error}"))?;
        let _ = std::fs::remove_file(&path);

        assert_eq!(
            read_back.vertices().len(),
            expected.len(),
            "{extension}: vertex count changed on the way through disk"
        );
        for (slot, (vertex, want)) in read_back.vertices().iter().zip(&expected).enumerate() {
            let got = Vec3::from_array(vertex.position);
            assert!(
                (got - *want).length() < 1e-3,
                "{extension}: vertex {slot} came back at {got:?}, not the posed {want:?} — \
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
fn a_batch_export_folder_is_remembered_when_the_setting_is_on() {
    let mut app = crate::app::app_test_support::test_app("batch-export-folder");
    let mut scene = app.active_context().expect("live test scene");
    scene.persistence.settings.remember_export_dir = true;

    scene.remember_export_folder(Path::new("/case/exports"));

    assert_eq!(
        scene.persistence.settings.last_export_dir.as_deref(),
        Some("/case/exports"),
        "a batch export folder must be persisted when the setting is on"
    );
}

#[test]
fn a_batch_export_folder_stays_out_of_settings_when_the_setting_is_off() {
    let mut app = crate::app::app_test_support::test_app("batch-export-folder-off");
    let mut scene = app.active_context().expect("live test scene");
    scene.persistence.settings.remember_export_dir = false;

    scene.remember_export_folder(Path::new("/case/exports"));

    assert_eq!(
        scene.persistence.last_export_dir.as_deref(),
        Some(Path::new("/case/exports")),
        "the current session still offers the folder"
    );
    assert!(
        scene.persistence.settings.last_export_dir.is_none(),
        "an off switch must keep the export folder out of the settings file"
    );
}
