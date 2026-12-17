use super::*;

#[test]
fn projection_matrix_is_orthographic_and_ignores_fovy() {
    let camera = Camera {
        orthographic_height: 120.0,
        near: 0.25,
        far: 2000.0,
        fovy: 20.0_f32.to_radians(),
        ..Camera::default()
    };
    let mut changed_fovy = camera;
    changed_fovy.fovy = 80.0_f32.to_radians();

    let baseline = occluview_render::camera_ortho_proj_matrix(&camera, 1.5).to_cols_array();
    let changed = occluview_render::camera_ortho_proj_matrix(&changed_fovy, 1.5).to_cols_array();
    assert!(
        baseline
            .into_iter()
            .zip(changed)
            .all(|(left, right)| (left - right).abs() <= f32::EPSILON),
        "orthographic projection should not depend on fovy"
    );
}

#[test]
fn studio_light_tracks_camera_basis() {
    let camera = Camera::default();
    let dir = camera_studio_light_dir(&camera);

    assert!(dir.is_finite());
    assert!((dir.length() - 1.0).abs() < 1e-5, "dir={dir}");
    let turned = Camera { yaw: 1.1, ..camera };
    let turned_dir = camera_studio_light_dir(&turned);
    assert!(turned_dir.is_finite());
    assert!((turned_dir.length() - 1.0).abs() < 1e-5, "dir={turned_dir}");
    assert!(turned_dir.dot(-turned.view_direction()) > 0.0);
    assert!(
        (turned_dir - dir).length() > 1e-3,
        "a yawed camera must rotate the light direction: base={dir} turned={turned_dir}"
    );
}
