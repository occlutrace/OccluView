//! Tests for wall thickness probing and nearest exit geometry.

use glam::{Affine3A, Quat, Vec3};
use occluview_core::{Mesh, Scene, SceneMesh, Vertex};

use crate::measure::tool::ThicknessReading;

use super::{nearest_exit, probe_wall_thickness};

/// Cube corners and outward-wound faces spanning `[min, max]^3`.
fn cube_parts(min: f32, max: f32, offset: u32) -> (Vec<Vertex>, Vec<u32>) {
    let corner = |x: f32, y: f32, z: f32| {
        Vertex::at(Vec3::new(x, y, z)).with_normal(Vec3::new(x, y, z).normalize())
    };
    let vertices = vec![
        corner(min, min, min),
        corner(max, min, min),
        corner(max, max, min),
        corner(min, max, min),
        corner(min, min, max),
        corner(max, min, max),
        corner(max, max, max),
        corner(min, max, max),
    ];
    let indices = [
        1, 2, 6, 1, 6, 5, // +X
        0, 4, 7, 0, 7, 3, // -X
        2, 3, 7, 2, 7, 6, // +Y
        0, 1, 5, 0, 5, 4, // -Y
        4, 5, 6, 4, 6, 7, // +Z
        0, 3, 2, 0, 2, 1, // -Z
    ]
    .iter()
    .map(|&i| i + offset)
    .collect();
    (vertices, indices)
}

/// A closed shell with a 2 mm wall.
fn shell_scene() -> Scene {
    let (mut vertices, mut indices) = cube_parts(-5.0, 5.0, 0);
    let (inner_v, inner_i) = cube_parts(-3.0, 3.0, 8);
    vertices.extend(inner_v);
    indices.extend(inner_i);
    let mesh = Mesh::new(Some("shell".into()), vertices, indices).expect("shell mesh");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    scene
}

#[test]
fn thickness_probe_reads_the_known_shell_wall() {
    let scene = shell_scene();
    // Face center: the corner normals cancel to +X, so the chord is the 2 mm wall.
    let hit = scene
        .pick_ray_hit(Vec3::new(20.0, 0.0, 0.0), -Vec3::X)
        .expect("outer face hit");
    assert!((hit.point.x - 5.0).abs() < 1.0e-4);
    let entry = &scene.meshes()[hit.layer_index];
    let probe = probe_wall_thickness(entry, hit.triangle_index, hit.point).expect("probe");
    match probe.reading {
        ThicknessReading::Wall { exit, thickness_mm } => {
            assert!(
                (thickness_mm - 2.0).abs() < 1.0e-3,
                "thickness {thickness_mm}"
            );
            assert!((exit.x - 3.0).abs() < 1.0e-3, "exit {exit}");
        }
        ThicknessReading::Open => panic!("closed shell must report a wall"),
    }
}

#[test]
fn a_stored_normal_along_the_wall_falls_back_to_the_face_normal() {
    let source = shell_scene();
    let original = &source.meshes()[0].mesh;
    let vertices = original
        .vertices()
        .iter()
        .map(|vertex| Vertex::at(Vec3::from_array(vertex.position)).with_normal(Vec3::Z))
        .collect();
    let mesh = Mesh::new(
        Some("tangent-normals".into()),
        vertices,
        original.indices().to_vec(),
    )
    .expect("tangent-normal shell");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let hit = scene
        .pick_ray_hit(Vec3::new(20.0, 0.0, 0.0), -Vec3::X)
        .expect("outer face hit");
    let entry = &scene.meshes()[hit.layer_index];
    let probe = probe_wall_thickness(entry, hit.triangle_index, hit.point).expect("probe");
    match probe.reading {
        ThicknessReading::Wall { exit, thickness_mm } => {
            assert!(
                (thickness_mm - 2.0).abs() < 1.0e-3,
                "thickness {thickness_mm}"
            );
            assert!((exit.x - 3.0).abs() < 1.0e-3, "exit {exit}");
        }
        ThicknessReading::Open => {
            panic!("a +X wall with tangential stored normals must probe inward")
        }
    }
}

/// One open sheet in the x = 0 plane facing +X, spanning y,z in [-1, 1].
fn sheet_mesh() -> Mesh {
    Mesh::new(
        Some("sheet".into()),
        vec![
            Vertex::at(Vec3::new(0.0, -1.0, -1.0)),
            Vertex::at(Vec3::new(0.0, 1.0, -1.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 1.0)),
            Vertex::at(Vec3::new(0.0, -1.0, 1.0)),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
    .expect("sheet mesh")
}

#[test]
fn transformed_two_wall_probe_does_not_stop_at_its_entry_triangle() {
    let front = sheet_mesh();
    let mut vertices = front.vertices().to_vec();
    vertices.extend(
        front
            .vertices()
            .iter()
            .map(|v| Vertex::at(Vec3::from_array(v.position) - Vec3::X * 2.0)),
    );
    let mut indices = front.indices().to_vec();
    indices.extend(front.indices().iter().map(|index| index + 4));
    let mesh = Mesh::new(Some("two walls".into()), vertices, indices).expect("walls");
    for shift in [0.0, 1_000.0, 10_000.0, 100_000.0] {
        for angle in [0.1, 0.33, 0.7, 1.3] {
            let mut entry = SceneMesh::new(mesh.clone());
            entry.transform = Affine3A::from_rotation_translation(
                Quat::from_rotation_z(angle),
                Vec3::splat(shift),
            );
            let origin = entry.transform.transform_point3(Vec3::new(0.0, 0.2, 0.1));
            let direction = entry.transform.transform_vector3(-Vec3::X).normalize();
            let (distance, _) = nearest_exit(&entry, 0, origin, direction)
                .unwrap_or_else(|| panic!("lost the farther wall at shift {shift}, angle {angle}"));
            assert!(
                (distance - 2.0).abs() < 0.05,
                "shift {shift}, angle {angle}, distance {distance}"
            );
        }
    }
}

#[test]
fn open_surface_reports_open_not_a_fake_number() {
    let entry = SceneMesh::new(sheet_mesh());
    let probe = probe_wall_thickness(&entry, 0, Vec3::new(0.0, 0.2, 0.1)).expect("probe");
    assert_eq!(probe.reading, ThicknessReading::Open);
}

#[test]
fn degenerate_triangle_refuses_to_probe() {
    // Zero-area triangle: no usable normal, so the probe must refuse.
    let p = Vec3::new(4.0, 4.0, 4.0);
    let mesh = Mesh::new(
        Some("degenerate".into()),
        vec![
            Vertex::at(Vec3::new(0.0, -1.0, -1.0)).with_normal(Vec3::X),
            Vertex::at(Vec3::new(0.0, 1.0, -1.0)).with_normal(Vec3::X),
            Vertex::at(Vec3::new(0.0, 1.0, 1.0)).with_normal(Vec3::X),
            Vertex::at(p),
            Vertex::at(p),
            Vertex::at(p),
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("mesh");
    let entry = SceneMesh::new(mesh);
    assert!(probe_wall_thickness(&entry, 1, p).is_none());
}

#[test]
fn nan_poisoned_exit_geometry_cannot_panic_or_poison_the_reading() {
    // Entry sheet is sane; a NaN triangle floats where the exit would be.
    let mut vertices = sheet_mesh().vertices().to_vec();
    let mut indices = sheet_mesh().indices().to_vec();
    let base = u32::try_from(vertices.len()).expect("small mesh");
    vertices.push(Vertex::at(Vec3::NAN));
    vertices.push(Vertex::at(Vec3::new(-2.0, 1.0, f32::NAN)));
    vertices.push(Vertex::at(Vec3::new(-2.0, f32::INFINITY, 1.0)));
    indices.extend([base, base + 1, base + 2]);
    let mesh = Mesh::new(Some("poisoned".into()), vertices, indices).expect("mesh");
    let entry = SceneMesh::new(mesh);
    let probe = probe_wall_thickness(&entry, 0, Vec3::new(0.0, 0.2, 0.1)).expect("probe");
    match probe.reading {
        ThicknessReading::Open => {}
        ThicknessReading::Wall { thickness_mm, .. } => {
            assert!(thickness_mm.is_finite(), "reading must never be NaN");
        }
    }
}

#[test]
fn probe_out_of_range_triangle_is_refused() {
    let entry = SceneMesh::new(sheet_mesh());
    assert!(probe_wall_thickness(&entry, 99, Vec3::ZERO).is_none());
    assert!(probe_wall_thickness(&entry, usize::MAX / 3, Vec3::ZERO).is_none());
    assert!(probe_wall_thickness(&entry, usize::MAX, Vec3::ZERO).is_none());
}

#[test]
fn non_finite_probe_point_is_refused() {
    let entry = SceneMesh::new(sheet_mesh());
    assert!(probe_wall_thickness(&entry, 0, Vec3::NAN).is_none());
    assert!(probe_wall_thickness(&entry, 0, Vec3::INFINITY).is_none());
}

#[test]
fn scaled_shell_probe_reads_world_wall_thickness() {
    let scene = shell_scene();
    let mesh = scene.meshes()[0].mesh.clone();
    let mut entry = SceneMesh::new(mesh);
    entry.transform = Affine3A::from_scale(Vec3::splat(2.0));
    let probe = probe_wall_thickness(&entry, 0, Vec3::new(10.0, 0.0, 0.0)).expect("probe");
    match probe.reading {
        ThicknessReading::Wall { exit, thickness_mm } => {
            assert!(
                (thickness_mm - 4.0).abs() < 1.0e-3,
                "thickness {thickness_mm}"
            );
            assert!((exit.x - 6.0).abs() < 1.0e-3, "exit {exit}");
        }
        ThicknessReading::Open => panic!("scaled shell must report a wall"),
    }
}

#[test]
fn mirrored_shell_without_stored_normals_still_probes_inward() {
    let source = shell_scene();
    let mesh = &source.meshes()[0].mesh;
    let vertices = mesh
        .vertices()
        .iter()
        .map(|vertex| Vertex::at(Vec3::from_array(vertex.position)))
        .collect();
    let mirrored = Mesh::new_preserving_sculpt_normals(
        Some("mirrored-shell".into()),
        vertices,
        mesh.indices().to_vec(),
    )
    .expect("mirrored shell mesh");
    let mut entry = SceneMesh::new(mirrored);
    entry.transform = Affine3A::from_scale(Vec3::new(-1.0, 1.0, 1.0));

    let probe =
        probe_wall_thickness(&entry, 2, Vec3::new(5.0, -2.0, 0.0)).expect("mirrored shell probe");
    match probe.reading {
        ThicknessReading::Wall { exit, thickness_mm } => {
            assert!(
                (thickness_mm - 2.0).abs() < 1.0e-3,
                "thickness {thickness_mm}"
            );
            assert!((exit.x - 3.0).abs() < 1.0e-3, "exit {exit}");
        }
        ThicknessReading::Open => panic!("a mirrored closed shell must report a wall"),
    }
}

#[test]
fn a_ten_micrometer_triangle_keeps_its_barycentric_weights() {
    let weights = super::barycentric_weights(
        Vec3::new(0.009, 0.0005, 0.0),
        Vec3::ZERO,
        Vec3::new(0.01, 0.0, 0.0),
        Vec3::new(0.0, 0.01, 0.0),
    );
    assert!(
        weights[1] > 0.89,
        "point near the second corner must weight it most: {weights:?}"
    );
}

#[test]
fn a_thin_facet_is_probed_across_its_wall() {
    // Two walls 1 mm apart with no authored normals. The probed facet is 5 nanometers wide, so
    // vertex normal reconstruction skips it and its corners carry a fallback axis in the wall.
    let positions = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 0.0, 0.000_005),
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(-1.0, 0.5, 2.0),
        Vec3::new(-1.0, 2.0, -1.0),
    ];
    let mesh = Mesh::new(
        Some("walls".into()),
        positions.map(Vertex::at).to_vec(),
        (0..6).collect(),
    )
    .expect("two walls");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));

    let probe = probe_wall_thickness(&scene.meshes()[0], 0, Vec3::new(0.0, 0.25, 0.000_001))
        .expect("probe");

    match probe.reading {
        ThicknessReading::Wall { thickness_mm, .. } => {
            assert!((thickness_mm - 1.0).abs() < 1e-4, "{thickness_mm}");
        }
        ThicknessReading::Open => panic!("the far wall is 1 mm behind the facet"),
    }
}

#[test]
fn audit_tools_128_1_inverted_stored_normals_fall_back_to_the_face() {
    let source = shell_scene();
    let original = &source.meshes()[0].mesh;
    let vertices = original
        .vertices()
        .iter()
        .map(|vertex| {
            Vertex::at(Vec3::from_array(vertex.position))
                .with_normal(-Vec3::from_array(vertex.normal))
        })
        .collect();
    let mesh = Mesh::new_preserving_sculpt_normals(
        Some("inverted-normals".into()),
        vertices,
        original.indices().to_vec(),
    )
    .expect("inverted-normal shell");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let hit = scene
        .pick_ray_hit(Vec3::new(20.0, 0.0, 0.0), -Vec3::X)
        .expect("outer face hit");
    let entry = &scene.meshes()[hit.layer_index];
    let probe = probe_wall_thickness(entry, hit.triangle_index, hit.point).expect("probe");
    match probe.reading {
        ThicknessReading::Wall { exit, thickness_mm } => {
            assert!(
                (thickness_mm - 2.0).abs() < 1.0e-3,
                "thickness {thickness_mm}"
            );
            assert!((exit.x - 3.0).abs() < 1.0e-3, "exit {exit}");
        }
        ThicknessReading::Open => panic!("inverted stored normals must yield to the face normal"),
    }
}
