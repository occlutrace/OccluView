use super::*;

#[test]
fn export_bakes_a_declared_zero_uv_channel_into_the_posed_mesh() -> Result<()> {
    let mut scene = exportable_scene()?;
    let mut builder = MeshBuilder::new().with_name("scan");
    for position in [Vec3::ZERO, Vec3::X, Vec3::Y] {
        builder.push_vertex(Vertex::at(position));
    }
    builder.push_triangle(0, 1, 2);
    builder.mark_texture_coordinates();
    let mesh = builder.build()?;
    assert!(mesh.has_uvs());
    scene.meshes_mut()[0].mesh = Arc::new(mesh);
    scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(10.0, 0.0, 0.0));

    assert!(
        posed_mesh(&scene.meshes()[0]).has_uvs(),
        "a declared UV channel must survive baking the layer transform"
    );
    Ok(())
}

#[test]
fn export_bakes_the_layer_transform_into_positions() -> Result<()> {
    let mut scene = exportable_scene()?;
    let original = scene.meshes()[0].mesh.vertices()[1].position;
    scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(10.0, -3.0, 2.0));

    let posed = posed_mesh(&scene.meshes()[0]);

    assert!((posed.vertices()[1].position[0] - original[0] - 10.0).abs() < 1e-4);
    assert!((posed.vertices()[1].position[1] - original[1] + 3.0).abs() < 1e-4);
    assert!((posed.vertices()[1].position[2] - original[2] - 2.0).abs() < 1e-4);
    Ok(())
}

#[test]
fn export_bakes_rotation_into_normals() -> Result<()> {
    let mut scene = exportable_scene()?;
    scene.meshes_mut()[0].transform = Affine3A::from_rotation_x(std::f32::consts::FRAC_PI_2);

    let posed = posed_mesh(&scene.meshes()[0]);

    let normal = posed.vertices()[0].normal;
    let length = normal.iter().map(|value| value * value).sum::<f32>().sqrt();
    assert!(
        (length - 1.0).abs() < 1e-3,
        "a baked normal must stay unit length, got {length}"
    );
    let before = scene.meshes()[0].mesh.vertices()[0].normal;
    assert!(
        (normal[1] - before[1]).abs() > 0.5 || (normal[2] - before[2]).abs() > 0.5,
        "a quarter turn must actually move the normal"
    );
    Ok(())
}

#[test]
fn an_identity_transform_leaves_the_mesh_byte_identical() -> Result<()> {
    let scene = exportable_scene()?;
    let posed = posed_mesh(&scene.meshes()[0]);
    assert_eq!(posed.vertices(), scene.meshes()[0].mesh.vertices());
    assert_eq!(posed.indices(), scene.meshes()[0].mesh.indices());
    Ok(())
}

#[test]
fn a_non_uniform_scale_transforms_normals_by_the_inverse_transpose() -> Result<()> {
    let mut scene = exportable_scene()?;
    let tilted = Mesh::new(
        Some("scan".into()),
        vec![
            Vertex::at(Vec3::ZERO).with_normal(Vec3::new(1.0, 1.0, 0.0)),
            Vertex::at(Vec3::X).with_normal(Vec3::new(1.0, 1.0, 0.0)),
            Vertex::at(Vec3::Y).with_normal(Vec3::new(1.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    )?;
    scene.meshes_mut()[0].mesh = Arc::new(tilted);
    scene.meshes_mut()[0].transform = Affine3A::from_scale(Vec3::new(2.0, 1.0, 1.0));

    let normal = posed_mesh(&scene.meshes()[0]).vertices()[0].normal;

    let expected = [0.447_213_6, 0.894_427_2, 0.0];
    for (axis, (got, want)) in normal.iter().zip(expected).enumerate() {
        assert!(
            (got - want).abs() < 1e-4,
            "axis {axis}: a scaled placement must keep the authored normal direction, got {got}, want {want}"
        );
    }
    Ok(())
}
