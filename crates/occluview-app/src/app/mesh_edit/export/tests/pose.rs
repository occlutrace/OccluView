use super::*;

#[test]
fn export_bakes_the_layer_transform_into_positions() -> Result<()> {
    let mut scene = exportable_scene()?;
    let original = scene.meshes()[0].mesh.vertices()[1].position;
    scene.meshes_mut()[0].transform =
        glam::Affine3A::from_translation(Vec3::new(10.0, -3.0, 2.0));

    let posed = posed_mesh(&scene.meshes()[0]);

    assert!((posed.vertices()[1].position[0] - original[0] - 10.0).abs() < 1e-4);
    assert!((posed.vertices()[1].position[1] - original[1] + 3.0).abs() < 1e-4);
    assert!((posed.vertices()[1].position[2] - original[2] - 2.0).abs() < 1e-4);
    Ok(())
}

#[test]
fn export_bakes_rotation_into_normals() -> Result<()> {
    let mut scene = exportable_scene()?;
    scene.meshes_mut()[0].transform =
        glam::Affine3A::from_rotation_x(std::f32::consts::FRAC_PI_2);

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
