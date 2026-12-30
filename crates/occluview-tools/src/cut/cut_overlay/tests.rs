use super::*;

#[test]
fn plane_basis_is_orthonormal_and_in_plane() {
    for normal in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(1.0, 2.0, 3.0)] {
        let n = normal.normalize();
        let (u, v) = plane_basis(n);
        assert!((u.length() - 1.0).abs() < 1e-5, "u unit");
        assert!((v.length() - 1.0).abs() < 1e-5, "v unit");
        assert!(u.dot(n).abs() < 1e-5, "u in plane");
        assert!(v.dot(n).abs() < 1e-5, "v in plane");
        assert!(u.dot(v).abs() < 1e-5, "u perp v");
    }
}

#[test]
fn contour_color_darkens_toward_slate() {
    let c = contour_color([1.0, 1.0, 1.0, 1.0]);
    assert!(c.r() < 200 && c.r() > 80, "r={}", c.r());
    let red = contour_color([1.0, 0.0, 0.0, 1.0]);
    assert!(red.r() > red.g() && red.r() > red.b());
}

#[test]
fn the_contour_is_the_tint_it_outlines_and_not_a_brighter_one() {
    let cobalt = [0.03_f32, 0.15, 0.79, 1.0];
    let contour = contour_color(cobalt);
    for (channel, drawn) in [(0_usize, contour.r()), (1, contour.g()), (2, contour.b())] {
        let surface = (cobalt[channel] * 255.0).round();
        assert!(
            f32::from(drawn) <= surface.mul_add(0.34, 30.0),
            "channel {channel}: the contour is {drawn} against a surface \
             byte of {surface}; it should be that byte mixed toward slate, \
             not a re-encoded one"
        );
    }
}

#[test]
fn two_neighbouring_stone_shades_still_get_different_contours() {
    let stone = contour_color([0.82, 0.68, 0.42, 1.0]);
    let plaster = contour_color([0.86, 0.83, 0.76, 1.0]);
    let spread = i32::from(stone.b()).abs_diff(i32::from(plaster.b()));
    assert!(
        spread > 20,
        "two stone shades produced contours {spread} levels apart"
    );
}

fn behind_eye_camera() -> Camera {
    Camera {
        distance: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        orthographic_height: 40.0,
        ..Camera::default()
    }
}

fn test_layer_id() -> SceneMeshId {
    use occluview_core::{Mesh, Scene, SceneMesh};
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(Mesh::empty()));
    scene.meshes()[index].id()
}

#[test]
fn contours_and_disc_paint_behind_the_orthographic_eye() {
    use glam::DVec3;
    use occluview_mesh_edit::scene::{LayerSection, SceneSection};

    let camera = behind_eye_camera();
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    let section = SceneSection {
        per_layer: vec![LayerSection {
            layer_id: test_layer_id(),
            polylines: vec![occluview_mesh_edit::SectionPolyline {
                points: vec![DVec3::new(-5.0, 0.0, 50.0), DVec3::new(5.0, 0.0, 50.0)],
                closed: false,
                material: None,
            }],
        }],
    };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        paint_section_contour(ui.painter(), &camera, rect, &section, |_| {
            egui::Color32::RED
        });
    });
    output.textures_delta.clear();
    assert!(
        !output.shapes.is_empty(),
        "a visible contour behind the orthographic eye must still paint"
    );

    let pose = DiscPose {
        center: Vec3::new(0.0, 0.0, 50.0),
        plane_normal: Vec3::Z,
        radius_mm: 4.0,
    };
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        paint_disc(ui.painter(), &camera, rect, pose, true);
    });
    output.textures_delta.clear();
    assert!(
        !output.shapes.is_empty(),
        "a visible cut disc behind the orthographic eye must still paint"
    );
}

#[test]
fn a_split_closed_contour_does_not_close_a_visible_fragment() {
    use glam::DVec3;
    use occluview_mesh_edit::scene::{LayerSection, SceneSection};

    let camera = behind_eye_camera();
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    let section = SceneSection {
        per_layer: vec![LayerSection {
            layer_id: test_layer_id(),
            polylines: vec![occluview_mesh_edit::SectionPolyline {
                points: vec![
                    DVec3::new(-5.0, 0.0, 0.0),
                    DVec3::new(5.0, 0.0, 0.0),
                    DVec3::new(f64::NAN, 0.0, 0.0),
                    DVec3::new(-3.0, 3.0, 0.0),
                    DVec3::new(3.0, 3.0, 0.0),
                ],
                closed: true,
                material: None,
            }],
        }],
    };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        paint_section_contour(ui.painter(), &camera, rect, &section, |_| {
            egui::Color32::RED
        });
    });
    output.textures_delta.clear();
    let paths: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Path(path) => Some(path),
            _ => None,
        })
        .collect();
    assert_eq!(paths.len(), 4, "two runs, each with halo and stroke");
    assert!(
        paths.iter().all(|path| path.points.len() == 2),
        "a split closed contour must leave each visible run open"
    );
}
