//! Tests for the PLY reader across ASCII and binary encodings.

use super::*;

#[test]
fn understated_face_counts_cannot_silently_discard_geometry() {
    for encoding in ["ascii", "binary_little_endian", "binary_big_endian"] {
        for declared in [0, 1] {
            let mut bytes = format!(
                "ply\nformat {encoding} 1.0\nelement vertex 4\n\
                 property float x\nproperty float y\nproperty float z\n\
                 element face {declared}\nproperty list uchar int vertex_indices\nend_header\n"
            )
            .into_bytes();
            for position in [
                [0.0_f32, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
            ] {
                if encoding == "ascii" {
                    bytes.extend_from_slice(
                        format!("{} {} {}\n", position[0], position[1], position[2]).as_bytes(),
                    );
                } else {
                    for component in position {
                        bytes.extend_from_slice(&if encoding == "binary_little_endian" {
                            component.to_le_bytes()
                        } else {
                            component.to_be_bytes()
                        });
                    }
                }
            }
            for triangle in [[0_i32, 1, 2], [2, 1, 3]] {
                if encoding == "ascii" {
                    bytes.extend_from_slice(
                        format!("3 {} {} {}\n", triangle[0], triangle[1], triangle[2]).as_bytes(),
                    );
                } else {
                    bytes.push(3);
                    for index in triangle {
                        bytes.extend_from_slice(&if encoding == "binary_little_endian" {
                            index.to_le_bytes()
                        } else {
                            index.to_be_bytes()
                        });
                    }
                }
            }
            let mesh = read(&bytes);
            assert!(
                mesh.is_err() || mesh.as_ref().is_ok_and(|mesh| mesh.triangle_count() == 2),
                "{encoding} count {declared} discarded a complete face"
            );
        }
    }
}

fn face_uv_file(format: &str, faces: &[([u32; 3], Vec<f32>)], faces_first: bool) -> Vec<u8> {
    let vertices = "element vertex 4\nproperty float x\nproperty float y\nproperty float z\n";
    let face_header = format!(
        "element face {}\nproperty list uchar int vertex_indices\nproperty list uchar float texcoord\n",
        faces.len()
    );
    let mut bytes = format!(
        "ply\nformat {format} 1.0\n{}{}end_header\n",
        if faces_first {
            face_header.as_str()
        } else {
            vertices
        },
        if faces_first {
            vertices
        } else {
            face_header.as_str()
        }
    )
    .into_bytes();
    for face_rows in if faces_first {
        [true, false]
    } else {
        [false, true]
    } {
        if face_rows {
            for (corners, coords) in faces {
                if format == "ascii" {
                    bytes.extend_from_slice(
                        format!(
                            "3 {} {} {} {}",
                            corners[0],
                            corners[1],
                            corners[2],
                            coords.len()
                        )
                        .as_bytes(),
                    );
                    for coord in coords {
                        bytes.extend_from_slice(format!(" {coord}").as_bytes());
                    }
                    bytes.push(b'\n');
                } else {
                    bytes.push(3);
                    for corner in corners {
                        bytes.extend_from_slice(&if format == "binary_big_endian" {
                            corner.to_be_bytes()
                        } else {
                            corner.to_le_bytes()
                        });
                    }
                    bytes.push(u8::try_from(coords.len()).expect("small UV list"));
                    for coord in coords {
                        bytes.extend_from_slice(&if format == "binary_big_endian" {
                            coord.to_be_bytes()
                        } else {
                            coord.to_le_bytes()
                        });
                    }
                }
            }
        } else if format == "ascii" {
            bytes.extend_from_slice(b"0 0 0\n1 0 0\n0 1 0\n1 1 0\n");
        } else {
            for value in [
                0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0,
            ] {
                bytes.extend_from_slice(&if format == "binary_big_endian" {
                    value.to_be_bytes()
                } else {
                    value.to_le_bytes()
                });
            }
        }
    }
    bytes
}

/// Read as the loader does once it has found the picture beside the file.
fn with_atlas(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_admitted(bytes, crate::MeshShading::Reconstructed, true)
}

#[test]
fn external_atlas_origin_and_legacy_native_uvs_are_distinct() {
    let faces = [([0, 1, 2], vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0])];
    let standard = face_uv_file("ascii", &faces, false);
    let current = with_atlas(&standard).expect("standard PLY");
    assert_eq!(current.vertices()[0].uv, [0.0, 1.0]);
    let legacy = String::from_utf8(standard).expect("ASCII").replacen(
        "format ascii 1.0\n",
        "format ascii 1.0\ncomment Generated by OccluView\n",
        1,
    );
    let preserved = with_atlas(legacy.as_bytes()).expect("legacy native PLY");
    assert_eq!(preserved.vertices()[0].uv, [0.0, 0.0]);
    let current_export = legacy.replacen(
        "comment Generated by OccluView\n",
        "comment Generated by OccluView\ncomment TextureCoordinateOrigin bottom-left\n",
        1,
    );
    let normalized = with_atlas(current_export.as_bytes()).expect("new native PLY");
    assert_eq!(normalized.vertices()[0].uv, [0.0, 1.0]);
}

#[test]
fn without_a_picture_the_seams_are_not_paid_for() {
    for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
        let faces = [
            ([0, 1, 2], vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0]),
            ([0, 2, 3], vec![0.5, 0.5, 0.0, 1.0, 1.0, 1.0]),
        ];
        let mesh = read(&face_uv_file(format, &faces, false)).expect("a seamed file opens");
        assert_eq!(mesh.vertices().len(), 4, "{format}: no vertex was copied");
        assert_eq!(mesh.triangle_count(), 2, "{format}");
        assert!(
            !mesh.has_uvs(),
            "{format}: coordinates nothing draws are dropped"
        );
    }
}

#[test]
fn face_uv_seams_copy_the_vertex_and_keep_the_surface() {
    for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
        for faces_first in [false, true] {
            let faces = [
                ([0, 1, 2], vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0]),
                ([0, 2, 3], vec![0.5, 0.5, 0.0, 1.0, 1.0, 1.0]),
            ];
            let mesh = with_atlas(&face_uv_file(format, &faces, faces_first))
                .unwrap_or_else(|error| panic!("{format}, {faces_first}: {error}"));
            assert_eq!(mesh.triangle_count(), 2, "{format}, {faces_first}");
            assert_eq!(mesh.vertices().len(), 5, "{format}, {faces_first}");
            let corner_uv = |triangle: usize, corner: usize| {
                let index = mesh.indices()[triangle * 3 + corner] as usize;
                (mesh.vertices()[index].position, mesh.vertices()[index].uv)
            };
            assert_eq!(corner_uv(0, 0), ([0.0, 0.0, 0.0], [0.0, 1.0]));
            assert_eq!(corner_uv(1, 0), ([0.0, 0.0, 0.0], [0.5, 0.5]));
            assert_eq!(corner_uv(0, 2), ([0.0, 1.0, 0.0], [0.0, 0.0]));
            assert_eq!(corner_uv(1, 1), ([0.0, 1.0, 0.0], [0.0, 0.0]));
            assert_eq!(corner_uv(1, 2), ([1.0, 1.0, 0.0], [1.0, 0.0]));
            assert_eq!(
                mesh.indices()[2],
                mesh.indices()[4],
                "vertex 2 agrees on its coordinate and is shared"
            );
            let matching = [
                faces[0].clone(),
                ([0, 2, 3], vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
            ];
            let mesh = with_atlas(&face_uv_file(format, &matching, faces_first))
                .expect("consistent coordinates");
            assert_eq!(mesh.vertices().len(), 4, "no seam, no copy");
            assert_eq!(mesh.triangle_count(), 2);
        }
    }
}

#[test]
fn a_polygon_fans_its_corner_coordinates_with_its_triangles() {
    let mut uvs = FaceTexCoords::new(true, false);
    uvs.face(
        &[0, 1, 2, 3],
        &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0],
        &[[0, 1, 2], [0, 2, 3]],
    )
    .expect("quad");
    assert_eq!(
        uvs.corners,
        [
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0]
        ]
    );
    let mut uvs = FaceTexCoords::new(true, false);
    uvs.face(&[0, 1], &[0.0; 4], &[])
        .expect("a line makes no triangle");
    assert!(uvs.corners.is_empty());
}

#[test]
fn face_uv_lists_require_two_coordinates_per_corner() {
    for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
        for count in [0, 1, 4, 5, 7, 8] {
            let faces = [([0, 1, 2], vec![0.0; count])];
            assert!(
                read(&face_uv_file(format, &faces, false)).is_err(),
                "{format}: {count}"
            );
        }
    }
}

#[test]
fn integer_face_uvs_require_integer_values() {
    let faces = vec![([0, 1, 2], vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0])];
    let bytes = face_uv_file("ascii", &faces, false);
    let text = String::from_utf8(bytes)
        .expect("ASCII")
        .replace("uchar float texcoord", "uchar int texcoord");
    assert!(
        read(text.as_bytes()).is_ok(),
        "integer coordinates remain supported"
    );
    let fractional = text.replace("6 0 0 1 0 0 1", "6 0.5 0 1 0 0 1");
    assert_ne!(
        fractional, text,
        "fixture includes a fractional integer token"
    );
    assert!(
        read(fractional.as_bytes()).is_err(),
        "integer UV property accepted a fraction"
    );
}

#[test]
fn integer_vertex_fields_are_preserved_in_every_encoding() {
    for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
        let mut bytes = format!(
            "ply\nformat {format} 1.0\nelement vertex 1\n\
             property int x\nproperty int y\nproperty int z\n\
             property int nx\nproperty int ny\nproperty int nz\n\
             property int s\nproperty int t\nend_header\n"
        )
        .into_bytes();
        let values = [2i32, -3, 4, 0, 0, 1, 1, -1];
        if format == "ascii" {
            bytes.extend_from_slice(b"2 -3 4 0 0 1 1 -1\n");
        } else {
            for value in values {
                bytes.extend_from_slice(&if format == "binary_big_endian" {
                    value.to_be_bytes()
                } else {
                    value.to_le_bytes()
                });
            }
        }
        let mesh = read(&bytes).expect("integer vertex fields");
        assert_eq!(mesh.vertices()[0].position, [2.0, -3.0, 4.0], "{format}");
        assert_eq!(mesh.vertices()[0].normal, [0.0, 0.0, 1.0], "{format}");
        assert_eq!(mesh.vertices()[0].uv, [1.0, 2.0], "{format}");
    }
}

#[test]
fn non_integer_ascii_vertex_properties_are_rejected() {
    for value in ["1.5", "NaN", "word"] {
        let bytes = format!(
            "ply\nformat ascii 1.0\nelement vertex 1\nproperty int x\nend_header\n{value}\n"
        );
        assert!(read(bytes.as_bytes()).is_err(), "accepted integer {value}");
    }
}

fn vertex_list_file(format: &str) -> Vec<u8> {
    let mut bytes = format!(
        "ply\nformat {format} 1.0\nelement vertex 2\n\
         property list uchar int neighbors\nproperty float x\n\
         property list uchar float weights\nproperty float y\nproperty float z\n\
         property list uchar uchar flags\nend_header\n"
    )
    .into_bytes();
    if format == "ascii" {
        bytes.extend_from_slice(b"2 8 9 1 1 0.5 2 3 2 10 11\n0 4 0 5 6 0\n");
    } else {
        let big = format == "binary_big_endian";
        bytes.push(2);
        for n in [8i32, 9] {
            bytes.extend_from_slice(&if big {
                n.to_be_bytes()
            } else {
                n.to_le_bytes()
            });
        }
        let float = |n: f32| {
            if big {
                n.to_be_bytes()
            } else {
                n.to_le_bytes()
            }
        };
        bytes.extend_from_slice(&float(1.0));
        bytes.push(1);
        bytes.extend_from_slice(&float(0.5));
        bytes.extend_from_slice(&float(2.0));
        bytes.extend_from_slice(&float(3.0));
        bytes.extend_from_slice(&[2, 10, 11, 0]);
        bytes.extend_from_slice(&float(4.0));
        bytes.push(0);
        bytes.extend_from_slice(&float(5.0));
        bytes.extend_from_slice(&float(6.0));
        bytes.push(0);
    }
    bytes
}

#[test]
fn vertex_lists_are_consumed_in_every_encoding() {
    for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
        let mesh = read(&vertex_list_file(format)).expect("valid vertex lists");
        assert_eq!(mesh.vertices()[0].position, [1.0, 2.0, 3.0], "{format}");
        assert_eq!(mesh.vertices()[1].position, [4.0, 5.0, 6.0], "{format}");
        assert!(mesh.is_point_cloud());
    }
}

#[test]
fn truncated_vertex_lists_are_rejected_in_every_encoding() {
    for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
        let mut bytes = vertex_list_file(format);
        bytes.truncate(bytes.len() - 2);
        assert!(read(&bytes).is_err(), "accepted truncated {format} list");
    }
}

#[test]
fn a_payload_with_an_unknown_format_is_not_decoded() {
    let header = "ply\nformat ascii 1.0\n\
             comment OccluViewTextureFormat webp\n\
             comment OccluViewTextureBase64 aGVsbG8=\n\
             element vertex 3\n\
             property float x\nproperty float y\nproperty float z\n\
             property float s\nproperty float t\n\
             end_header\n0 0 0 0 1\n1 0 0 1 1\n0 1 0 0 0\n";
    let mesh = read(header.as_bytes()).expect("the mesh still reads");
    assert!(
        mesh.texture().is_none(),
        "an unknown payload is not decoded"
    );
}

/// A PLY whose header carries an encoded PNG still decodes to that image.
#[test]
fn a_legacy_embedded_ply_header_still_decodes_to_its_image() {
    // 1x1 opaque red PNG.
    const RED_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
    let header = format!(
        "ply\nformat ascii 1.0\n\
             comment OccluViewTextureFormat png\n\
             comment OccluViewTextureWidth 1\n\
             comment OccluViewTextureHeight 1\n\
             comment OccluViewTextureBase64 {RED_PNG}\n\
             element vertex 3\n\
             property float x\nproperty float y\nproperty float z\n\
             property float s\nproperty float t\n\
             end_header\n0 0 0 0 1\n1 0 0 1 1\n0 1 0 0 0\n"
    );
    let mesh = read(header.as_bytes()).expect("the legacy file still reads");
    let texture = mesh.texture().expect("the legacy image decodes");
    assert_eq!((texture.width(), texture.height()), (1, 1));
    assert_eq!(texture.rgba(), vec![255, 0, 0, 255]);
}

#[test]
fn an_embedded_texture_keeps_face_texcoord_lists() {
    const RED_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
    let header = format!(
        "ply\nformat ascii 1.0\n\
             comment OccluViewTextureFormat png\n\
             comment OccluViewTextureBase64 {RED_PNG}\n\
             element vertex 3\n\
             property float x\nproperty float y\nproperty float z\n\
             element face 1\n\
             property list uchar int vertex_indices\n\
             property list uchar float texcoord\n\
             end_header\n0 0 0\n1 0 0\n0 1 0\n\
             3 0 1 2 6 0 0 1 0 0 1\n"
    );
    let mesh = read(header.as_bytes()).expect("a textured PLY with corner UVs");
    assert!(mesh.has_uvs());
    assert!(
        mesh.texture().is_some(),
        "the embedded image attaches when corner UVs are kept"
    );
    assert_eq!(mesh.vertices()[0].uv, [0.0, 0.0]);
}

#[test]
fn a_declared_vertex_uv_channel_is_reported_with_no_vertices() {
    for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
        let bytes = format!(
            "ply\nformat {format} 1.0\nelement vertex 0\n\
             property float x\nproperty float y\nproperty float z\n\
             property float s\nproperty float t\nend_header\n"
        );
        let mesh = read(bytes.as_bytes()).expect("an empty vertex element is an empty mesh");
        assert_eq!(mesh.vertices().len(), 0, "{format}");
        assert!(
            mesh.has_uvs(),
            "{format}: the declared channel must be reported"
        );
    }
}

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
        * u64::try_from(std::mem::size_of::<FaceRow>()).expect("row size fits");
    let held_bytes = u64::try_from(bytes.len()).expect("length fits");
    assert!(
        estimate >= held_bytes + buffered_rows,
        "estimate {estimate} does not cover the held file plus {FACES} buffered rows \
         ({buffered_rows} bytes)"
    );
}
