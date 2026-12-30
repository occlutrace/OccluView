//! OBJ fast-path point cloud, color and BOM tests.

use glam::Vec3;
use occluview_formats::FormatError;

use super::super::FormatKind;
use super::super::*;

#[test]
fn obj_fast_path_builds_triangle_mesh_with_vertex_colors_when_faces_exist() {
    let bytes = br"
v 0 0 0 255 200 100
v 1 0 0
v 0 1 0 0.5 0.25 0.0
f 1 2 3
";

    let mesh = fast_obj_thumbnail_mesh(bytes).expect("fast OBJ thumbnail");

    assert!(!mesh.is_point_cloud());
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.vertices()[0].color, [255, 200, 100, 255]);
    assert_eq!(mesh.vertices()[2].color, [128, 64, 0, 255]);
}

#[test]
fn obj_fast_path_tolerates_bom_and_non_utf8_comment_metadata() {
    let mut bytes = Vec::from(&b"\xef\xbb\xbf# scanner metadata "[..]);
    bytes.extend_from_slice(&[0xff, 0xfe, b'\n']);
    bytes.extend_from_slice(
        br"mtllib scan.mtl
usemtl scan
v 0 0 0 255 200 100
v 1 0 0 210 170 120
v 0 1 0 240 220 180
f 1/1 2/2 3/3
",
    );

    let mesh = fast_obj_thumbnail_mesh(&bytes).expect("fast OBJ thumbnail");

    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.vertices()[0].color, [255, 200, 100, 255]);
}

#[test]
fn obj_fast_path_keeps_vertex_only_files_as_point_cloud() {
    let bytes = br"
v 0 0 0 255 200 100
v 1 0 0
v 0 1 0 0.5 0.25 0.0
";

    let mesh = fast_obj_thumbnail_mesh(bytes).expect("fast OBJ thumbnail");

    assert!(mesh.is_point_cloud());
    assert_eq!(mesh.vertices().len(), 3);
}

#[test]
fn obj_point_cloud_fast_path_skips_non_finite_positions() {
    let bytes = b"v 0 0 0\nv nan 0 0\nv 1 0 0\n";

    let mesh = fast_obj_thumbnail_mesh(bytes).expect("fast OBJ point cloud");

    assert!(mesh.is_point_cloud());
    assert_eq!(mesh.vertices().len(), 2);
    assert!(
        mesh.vertices()
            .iter()
            .all(|vertex| vertex.position.iter().all(|value| value.is_finite()))
    );
}

#[test]
fn integer_colors_match_the_full_reader() {
    for (rows, expected) in [
        (
            "v 0 0 0 1 0 0\nv 1 0 0 0 1 0\nv 0 1 0 0 0 1\n",
            [255, 0, 0, 255],
        ),
        (
            "v 0 0 0 1 0 0\nv 1 0 0 0 1 0\nv 0 1 0 0 0 9\n",
            [1, 0, 0, 255],
        ),
    ] {
        let text = format!("{rows}f 1 2 3\n");
        let fast = fast_obj_thumbnail_mesh(text.as_bytes()).expect("fast OBJ");
        let full = occluview_formats::obj::read(text.as_bytes()).expect("full OBJ");
        assert_eq!(fast.vertices()[0].color, expected);
        assert_eq!(full.vertices()[0].color, expected);
    }
}

#[test]
fn fast_obj_refuses_non_finite_vertex_color_channels() {
    for channel in ["nan", "inf"] {
        let text = format!("v 0 0 0 {channel} 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
        assert!(matches!(
            fast_obj_thumbnail_mesh(text.as_bytes()),
            Err(FormatError::Malformed { .. })
        ));
        assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Obj, text.as_bytes()).is_none());
    }
}

#[test]
fn obj_fast_path_declines_a_point_cloud_with_no_finite_vertex() {
    let bytes = b"v nan 0 0\nv inf 0 0\n";

    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Obj, bytes).is_none());
    assert!(
        fast_obj_thumbnail_mesh(bytes)
            .expect("empty point cloud")
            .vertices()
            .is_empty()
    );
}

#[test]
fn obj_fast_path_declines_when_declared_faces_are_all_degenerate() {
    let bytes = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 1 1\nf 2 2 2\n";
    assert!(matches!(
        fast_obj_thumbnail_mesh(bytes),
        Err(FormatError::Deferred { .. })
    ));
}

#[test]
fn obj_concave_quad_keeps_its_polygon_area() {
    let bytes = b"v 4 0 0\nv 1 0.5 0\nv 0 4 0\nv 0 0 0\nf 1 2 3 4\n";
    let mesh = fast_obj_thumbnail_mesh(bytes).expect("concave OBJ face");
    let vertices = mesh.vertices();
    let area: f32 = mesh
        .indices()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|triangle| {
            let a = Vec3::from_array(vertices[triangle[0] as usize].position);
            let b = Vec3::from_array(vertices[triangle[1] as usize].position);
            let c = Vec3::from_array(vertices[triangle[2] as usize].position);
            (b - a).cross(c - a).length() * 0.5
        })
        .sum();
    assert!(
        (area - 3.0).abs() < 1.0e-4,
        "concave quad area must stay 3.0, got {area}"
    );
}

#[test]
fn obj_faces_keep_authored_vertex_normals() {
    let bytes = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 1 0 0\nf 1//1 2//1 3//1\n";
    match fast_obj_thumbnail_mesh(bytes) {
        Ok(mesh) => {
            assert!(!mesh.vertices().is_empty(), "face must produce vertices");
            for vertex in mesh.vertices() {
                assert_eq!(
                    vertex.normal,
                    [1.0, 0.0, 0.0],
                    "the authored vn normal must not be replaced by a smoothed one"
                );
            }
        }
        Err(FormatError::Deferred { .. }) => {}
        Err(error) => panic!("unexpected OBJ error: {error}"),
    }
}
