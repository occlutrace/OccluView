//! Face rows declared before vertices: winding, area, point clouds, and the memory estimate.

use super::*;

#[test]
fn face_before_vertices_keeps_polygon_winding() {
    let positions = [
        [0.0_f32, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [2.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    for encoding in ["ascii", "binary_little_endian", "binary_big_endian"] {
        let big = encoding == "binary_big_endian";
        let mut bytes = format!(
            "ply\nformat {encoding} 1.0\nelement face 1\n\
             property list uchar int vertex_indices\nelement vertex 7\n\
             property float x\nproperty float y\nproperty float z\nend_header\n"
        )
        .into_bytes();
        if encoding == "ascii" {
            bytes.extend_from_slice(b"7 0 1 2 3 4 5 6\n");
            for p in positions {
                bytes.extend_from_slice(format!("{} {} {}\n", p[0], p[1], p[2]).as_bytes());
            }
        } else {
            bytes.push(7);
            for corner in 0_i32..7 {
                bytes.extend_from_slice(&if big {
                    corner.to_be_bytes()
                } else {
                    corner.to_le_bytes()
                });
            }
            for p in positions {
                for component in p {
                    bytes.extend_from_slice(&if big {
                        component.to_be_bytes()
                    } else {
                        component.to_le_bytes()
                    });
                }
            }
        }
        let mesh = read(&bytes).expect("a PLY whose face element precedes the vertex element");
        let vertices = mesh.vertices();
        assert_eq!(mesh.triangle_count(), 5, "{encoding}");
        for tri in mesh.indices().as_chunks::<3>().0 {
            let a = vertices[tri[0] as usize].position;
            let b = vertices[tri[1] as usize].position;
            let c = vertices[tri[2] as usize].position;
            let signed = f64::from(b[0] - a[0]) * f64::from(c[1] - a[1])
                - f64::from(b[1] - a[1]) * f64::from(c[0] - a[0]);
            assert!(
                signed >= 0.0,
                "{encoding}: triangle {tri:?} is wound against the concave face outline: signed area {signed}"
            );
        }
    }
}

#[test]
fn ply_face_before_vertex_keeps_concave_triangulation_area() {
    // The L-shaped face covers the 2x2 square minus the [0,1]x[1,2] corner:
    // area 4 - 1 = 3. Element declaration order changes only the row order.
    let ply = "ply\nformat ascii 1.0\n\
        element face 1\n\
        property list uchar int vertex_indices\n\
        element vertex 6\n\
        property float x\nproperty float y\nproperty float z\n\
        end_header\n\
        6 0 1 2 3 4 5\n\
        0 0 0\n2 0 0\n2 2 0\n1 2 0\n1 1 0\n0 1 0\n";
    let mesh = read(ply.as_bytes()).expect("a PLY may declare the face element before vertex");
    assert_eq!(mesh.triangle_count(), 4);
    let mut covered_area = 0.0_f64;
    for triangle in mesh.indices().as_chunks::<3>().0 {
        let a = mesh.vertices()[triangle[0] as usize].position;
        let b = mesh.vertices()[triangle[1] as usize].position;
        let c = mesh.vertices()[triangle[2] as usize].position;
        let cross = f64::from(b[0] - a[0]) * f64::from(c[1] - a[1])
            - f64::from(b[1] - a[1]) * f64::from(c[0] - a[0]);
        covered_area += cross.abs() * 0.5;
    }
    assert!(
        (covered_area - 3.0).abs() < 1e-9,
        "triangulation covers area {covered_area}, but the polygon area is 3"
    );
}

/// A zero-row `face` element declares no faces, so the vertices are still a point cloud.
#[test]
fn point_cloud_with_empty_face_element_stays_a_point_cloud() {
    for encoding in ["ascii", "binary_little_endian", "binary_big_endian"] {
        let big = encoding == "binary_big_endian";
        let vertex_header = "element vertex 3\n\
             property float x\nproperty float y\nproperty float z\n";
        let without_faces = format!("ply\nformat {encoding} 1.0\n{vertex_header}end_header\n");
        let with_empty_faces = format!(
            "ply\nformat {encoding} 1.0\n{vertex_header}\
             element face 0\nproperty list uchar int vertex_indices\nend_header\n"
        );
        let mut data = Vec::new();
        for p in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            if encoding == "ascii" {
                data.extend_from_slice(format!("{} {} {}\n", p[0], p[1], p[2]).as_bytes());
            } else {
                for component in p {
                    data.extend_from_slice(&if big {
                        component.to_be_bytes()
                    } else {
                        component.to_le_bytes()
                    });
                }
            }
        }
        let mut bare = without_faces.into_bytes();
        bare.extend_from_slice(&data);
        let mut declared = with_empty_faces.into_bytes();
        declared.extend_from_slice(&data);

        let bare_mesh = read(&bare).expect("point cloud without faces");
        let declared_mesh = read(&declared).expect("point cloud with an empty face element");
        assert!(
            bare_mesh.is_point_cloud(),
            "{encoding}: baseline point cloud"
        );
        assert_eq!(declared_mesh.vertices().len(), 3, "{encoding}");
        assert!(
            declared_mesh.is_point_cloud(),
            "{encoding}: a zero-row face element must not turn the points into an empty surface"
        );
    }
}

#[test]
fn ply_deferred_face_rows_are_covered_by_the_estimate() {
    const FACES: usize = 200_000;
    let mut bytes = format!(
        "ply\nformat ascii 1.0\nelement face {FACES}\n\
         property list uchar int vertex_indices\n\
         element vertex 1\n\
         property float x\nproperty float y\nproperty float z\nend_header\n"
    )
    .into_bytes();
    for _ in 0..FACES {
        bytes.extend_from_slice(b"0\n");
    }
    bytes.extend_from_slice(b"0 0 0\n");

    let mesh = read(&bytes).expect("a face-before-vertex PLY is read");
    assert_eq!(mesh.vertices().len(), 1);
    assert_eq!(mesh.triangle_count(), 0);

    let estimate =
        crate::support::memory::estimate_file_peak_bytes(crate::probe::FormatKind::Ply, &bytes, 0)
            .expect("the crafted PLY fits the import estimate");
    let buffered_rows = u64::try_from(FACES).expect("face count fits")
        * u64::try_from(size_of::<FaceRow>()).expect("row size fits");
    let held_bytes = u64::try_from(bytes.len()).expect("length fits");
    assert!(
        estimate >= held_bytes + buffered_rows,
        "estimate {estimate} does not cover the held file plus {FACES} buffered rows \
         ({buffered_rows} bytes)"
    );
}
