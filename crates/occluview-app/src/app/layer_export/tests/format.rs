//! Export format tests: extension parsing, payload checks, and representable formats.

use super::*;

#[test]
fn layer_export_format_is_selected_from_output_extension() -> Result<()> {
    let locale = LocaleManager::for_tests();
    assert_eq!(
        mesh_export_format_from_path(Path::new("edited.stl"), &locale).ok(),
        Some(MeshWriteFormat::StlBinary)
    );
    assert_eq!(
        mesh_export_format_from_path(Path::new("edited.ply"), &locale).ok(),
        Some(MeshWriteFormat::PlyBinaryLittleEndian)
    );
    assert_eq!(
        mesh_export_format_from_path(Path::new("edited.obj"), &locale).ok(),
        Some(MeshWriteFormat::Obj)
    );
    let error = match mesh_export_format_from_path(Path::new("edited.glb"), &locale) {
        Ok(format) => {
            return Err(anyhow::anyhow!(
                "glb should not be an edit export target, got {format:?}"
            ));
        }
        Err(error) => error,
    };
    assert!(error.to_string().contains("unsupported export format"));
    Ok(())
}

#[test]
fn default_layer_export_name_uses_source_format() -> Result<()> {
    let scene = exportable_scene()?;
    let paths = vec![PathBuf::from("very-long-scan-name.stl")];

    let format = automatic_export_format(&paths, 0, &scene.meshes()[0].mesh);
    let name = default_layer_export_name(&paths, &scene, 0, format);

    assert_eq!(format, MeshWriteFormat::StlBinary);
    assert_eq!(name, "very-long-scan-name-edited.stl");
    Ok(())
}

#[test]
fn a_scan_keeps_its_own_writable_format() {
    let Ok(scene) = exportable_scene() else {
        panic!("required test setup or expected result was missing");
    };
    let plain = (*scene.meshes()[0].mesh).clone();

    for (path, expected) in [
        ("upper.stl", MeshWriteFormat::StlBinary),
        ("upper.ply", MeshWriteFormat::PlyBinaryLittleEndian),
        ("upper.obj", MeshWriteFormat::Obj),
    ] {
        let paths = vec![PathBuf::from(path)];
        assert_eq!(
            automatic_export_format(&paths, 0, &plain),
            expected,
            "a geometry-only scan opened as {path} saves as {path}"
        );
    }
}

#[test]
fn a_forced_stl_falls_back_to_ply_for_a_point_cloud() {
    let cloud = Mesh::point_cloud(Some("points".to_owned()), vec![Vertex::at(Vec3::ZERO)]);
    assert_eq!(
        representable_export_format(MeshWriteFormat::StlBinary, &cloud),
        MeshWriteFormat::PlyBinaryLittleEndian
    );
    let paths = vec![PathBuf::from("points.stl")];
    assert_eq!(
        automatic_export_format(&paths, 0, &cloud),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a point cloud is never proposed as STL, whatever it was opened as"
    );

    let Ok(scene) = exportable_scene() else {
        panic!("required test setup or expected result was missing");
    };
    let Some(entry) = scene.meshes().first() else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        representable_export_format(MeshWriteFormat::StlBinary, &entry.mesh),
        MeshWriteFormat::StlBinary,
        "a plain triangle mesh keeps STL"
    );
}

#[test]
fn a_forced_stl_falls_back_to_ply_so_colour_is_not_thrown_away() {
    use occluview_core::MeshTexture;

    let Ok(scene) = exportable_scene() else {
        panic!("required test setup or expected result was missing");
    };
    let mut textured = (*scene.meshes()[0].mesh).clone();
    textured.set_texture(MeshTexture::new(1, 1, vec![1, 2, 3, 255]));
    assert_eq!(
        representable_export_format(MeshWriteFormat::StlBinary, &textured),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a textured scan must not be proposed as STL"
    );

    let coloured = Mesh::new(
        Some("coloured".to_owned()),
        vec![
            Vertex::at(Vec3::ZERO).with_color([210, 180, 120, 255]),
            Vertex::at(Vec3::X).with_color([220, 170, 110, 255]),
            Vertex::at(Vec3::Y).with_color([230, 160, 100, 255]),
        ],
        vec![0, 1, 2],
    );
    let Ok(coloured) = coloured else {
        panic!("the colored fixture is a valid mesh")
    };
    assert!(coloured.has_vertex_colors());
    assert_eq!(
        representable_export_format(MeshWriteFormat::StlBinary, &coloured),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a vertex-coloured scan must not be proposed as STL"
    );

    let mapped = Mesh::new(
        Some("mapped".to_owned()),
        vec![
            Vertex::at(Vec3::ZERO).with_uv([0.0, 1.0]),
            Vertex::at(Vec3::X).with_uv([1.0, 1.0]),
            Vertex::at(Vec3::Y).with_uv([0.0, 0.0]),
        ],
        vec![0, 1, 2],
    );
    let Ok(mapped) = mapped else {
        panic!("the UV-mapped fixture is a valid mesh")
    };
    assert!(mapped.has_uvs());
    assert_eq!(
        representable_export_format(MeshWriteFormat::StlBinary, &mapped),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a mapped scan must not be proposed as STL"
    );

    assert_eq!(
        representable_export_format(MeshWriteFormat::PlyBinaryLittleEndian, &coloured),
        MeshWriteFormat::PlyBinaryLittleEndian
    );
    assert_eq!(
        representable_export_format(MeshWriteFormat::Obj, &coloured),
        MeshWriteFormat::Obj
    );
}

#[test]
fn a_read_only_input_is_offered_the_format_that_carries_what_it_holds() {
    use occluview_core::MeshTexture;

    let paths = vec![PathBuf::from("/scans/upper.glb")];

    let Ok(scene) = exportable_scene() else {
        panic!("required test setup or expected result was missing");
    };
    let mut textured = (*scene.meshes()[0].mesh).clone();
    textured.set_texture(MeshTexture::new(1, 1, vec![1, 2, 3, 255]));
    let proposed =
        representable_export_format(automatic_export_format(&paths, 0, &textured), &textured);
    assert_eq!(
        proposed,
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a textured .glb must be offered PLY, not a colourless STL"
    );
    assert_eq!(mesh_write_extension(proposed), "ply");

    let coloured = Mesh::new(
        Some("upper".to_owned()),
        vec![
            Vertex::at(Vec3::ZERO).with_color([210, 180, 120, 255]),
            Vertex::at(Vec3::X).with_color([220, 170, 110, 255]),
            Vertex::at(Vec3::Y).with_color([230, 160, 100, 255]),
        ],
        vec![0, 1, 2],
    );
    let Ok(coloured) = coloured else {
        panic!("the colored fixture is a valid mesh")
    };
    assert_eq!(
        automatic_export_format(&paths, 0, &coloured),
        MeshWriteFormat::PlyBinaryLittleEndian
    );

    let mapped = Mesh::new(
        Some("upper".to_owned()),
        vec![
            Vertex::at(Vec3::ZERO).with_uv([0.0, 1.0]),
            Vertex::at(Vec3::X).with_uv([1.0, 1.0]),
            Vertex::at(Vec3::Y).with_uv([0.0, 0.0]),
        ],
        vec![0, 1, 2],
    );
    let Ok(mapped) = mapped else {
        panic!("the UV-mapped fixture is a valid mesh")
    };
    assert_eq!(
        automatic_export_format(&paths, 0, &mapped),
        MeshWriteFormat::PlyBinaryLittleEndian
    );

    let Ok(plain) = exportable_scene().map(|scene| (*scene.meshes()[0].mesh).clone()) else {
        panic!("required test setup or expected result was missing");
    };
    assert!(!plain.has_vertex_colors() && !plain.has_uvs() && plain.texture().is_none());
    let proposed = representable_export_format(automatic_export_format(&paths, 0, &plain), &plain);
    assert_eq!(
        proposed,
        MeshWriteFormat::StlBinary,
        "a geometry-only scan written as STL loses nothing, so STL is right"
    );
}

#[test]
fn a_source_format_that_cannot_carry_the_payload_yields_to_ply() {
    use occluview_core::MeshTexture;

    let Ok(scene) = exportable_scene() else {
        panic!("required test setup or expected result was missing");
    };
    let mut textured = (*scene.meshes()[0].mesh).clone();
    textured.set_texture(MeshTexture::new(1, 1, vec![1, 2, 3, 255]));

    assert_eq!(
        automatic_export_format(&[PathBuf::from("upper.obj")], 0, &textured),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "OBJ cannot hold an atlas, so a textured scan is saved as PLY"
    );
    assert_eq!(
        automatic_export_format(&[PathBuf::from("upper.stl")], 0, &textured),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "STL cannot hold an atlas either"
    );
    assert_eq!(
        automatic_export_format(&[PathBuf::from("upper.ply")], 0, &textured),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "PLY already is the format that holds it"
    );

    let coloured = Mesh::new(
        Some("upper".to_owned()),
        vec![
            Vertex::at(Vec3::ZERO).with_color([210, 180, 120, 255]),
            Vertex::at(Vec3::X).with_color([220, 170, 110, 255]),
            Vertex::at(Vec3::Y).with_color([230, 160, 100, 255]),
        ],
        vec![0, 1, 2],
    );
    let Ok(coloured) = coloured else {
        panic!("the colored fixture is a valid mesh")
    };
    assert_eq!(
        automatic_export_format(&[PathBuf::from("upper.stl")], 0, &coloured),
        MeshWriteFormat::PlyBinaryLittleEndian
    );
    assert_eq!(
        automatic_export_format(&[PathBuf::from("upper.obj")], 0, &coloured),
        MeshWriteFormat::Obj,
        "OBJ carries vertex colour, so a colour-only scan keeps OBJ"
    );
}

#[test]
fn a_merged_scene_takes_the_format_its_geometry_and_payload_can_be_written_as() {
    use occluview_core::MeshTexture;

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
        format_for_mesh_payload(&triangle),
        MeshWriteFormat::StlBinary,
        "a merged geometry-only triangle scene is written as STL"
    );
    assert_eq!(
        format_for_mesh_payload(&cloud),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a merged point cloud cannot be written as STL, so it clamps to PLY"
    );

    let mut textured = triangle;
    textured.set_texture(MeshTexture::new(1, 1, vec![1, 2, 3, 255]));
    assert_eq!(
        format_for_mesh_payload(&textured),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "a merged scene with colour keeps it in PLY instead of losing it in STL"
    );
}
