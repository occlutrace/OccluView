    use super::*;
    use crate::MeshWriteFormat;
    use occluview_core::{MeshTexture, Vertex};
    use std::str;

    fn sample_triangle_mesh() -> Mesh {
        let mut mesh = Mesh::new(
            Some("sample".to_string()),
            vec![
                Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0))
                    .with_normal(glam::Vec3::new(0.0, 0.0, 1.0))
                    .with_color([210, 180, 120, 255])
                    .with_uv([0.0, 0.0]),
                Vertex::at(glam::Vec3::new(1.0, 0.0, 0.0))
                    .with_normal(glam::Vec3::new(0.0, 0.0, 1.0))
                    .with_color([220, 170, 110, 255])
                    .with_uv([1.0, 0.0]),
                Vertex::at(glam::Vec3::new(0.0, 1.0, 0.0))
                    .with_normal(glam::Vec3::new(0.0, 0.0, 1.0))
                    .with_color([230, 160, 100, 255])
                    .with_uv([0.0, 1.0]),
            ],
            vec![0, 1, 2],
        )
        .expect("sample mesh");
        mesh.set_texture(MeshTexture::white_1x1());
        mesh
    }

    /// Baking an atlas replaces vertex colours and drops UVs; both losses are
    /// reported.
    #[test]
    fn bakes_an_atlas_into_vertex_colour_and_reports_the_colour_it_replaces() {
        let mesh = sample_triangle_mesh();
        assert!(
            mesh.has_vertex_colors(),
            "the fixture must carry colours for this test to mean anything"
        );
        let mut bytes = Vec::new();
        let written = crate::write::write_mesh(
            &mut bytes,
            &mesh,
            MeshWriteFormat::Obj,
            MeshWriteOptions::default(),
        )
        .expect("write obj");
        assert_eq!(written.format, MeshWriteFormat::Obj);
        assert_eq!(written.vertices, 3);
        assert_eq!(written.triangles, 1);
        assert_eq!(
            written.warnings,
            vec![
                MeshWriteWarning::VertexColorsNotWritten,
                MeshWriteWarning::UvsNotWritten
            ],
            "the export says what the atlas replaced and the coordinates it left behind"
        );

        let text = str::from_utf8(&bytes).expect("obj text");
        // The white atlas samples to white on every vertex.
        assert!(
            text.contains("v 0 0 0 255 255 255"),
            "the baked colour goes on the vertex:\n{text}"
        );
        assert!(
            !text.contains("210 180 120"),
            "the replaced colour is not written as well:\n{text}"
        );
        // No image travels, so `vt` would reference nothing and pull a reader
        // into an empty texture mode that draws the scan white.
        assert!(
            !text.contains("vt "),
            "no dangling texture coordinates are written:\n{text}"
        );
        assert!(text.contains("f 1//1 2//2 3//3"));
    }

    /// With no atlas, the mesh's own colours are written unchanged.
    #[test]
    fn keeps_vertex_colours_when_there_is_no_atlas() {
        let mut mesh = sample_triangle_mesh();
        mesh.clear_texture();
        let mut bytes = Vec::new();
        let written = crate::write::write_mesh(
            &mut bytes,
            &mesh,
            MeshWriteFormat::Obj,
            MeshWriteOptions::default(),
        )
        .expect("write obj");
        assert!(
            written.warnings.is_empty(),
            "nothing was lost: {:?}",
            written.warnings
        );
        let text = str::from_utf8(&bytes).expect("obj text");
        assert!(text.contains("v 0 0 0 210 180 120"));
    }

    #[test]
    fn preserves_point_cloud_vertices_with_obj_point_elements() {
        let mesh = Mesh::point_cloud(
            Some("cloud".to_string()),
            vec![
                Vertex::at(glam::Vec3::new(1.0, 2.0, 3.0))
                    .with_normal(glam::Vec3::Z)
                    .with_color([11, 22, 33, 255]),
                Vertex::at(glam::Vec3::new(4.0, 5.0, 6.0)).with_normal(glam::Vec3::Z),
            ],
        );
        let mut bytes = Vec::new();
        crate::write::write_mesh(
            &mut bytes,
            &mesh,
            MeshWriteFormat::Obj,
            MeshWriteOptions::default(),
        )
        .expect("write point-cloud obj");
        let text = str::from_utf8(&bytes).expect("obj text");
        assert!(text.contains("p 1 2"));

        let round_trip = crate::obj::read(&bytes).expect("read point-cloud obj");
        assert!(round_trip.is_point_cloud());
        assert_eq!(round_trip.vertices().len(), 2);
        assert_eq!(
            round_trip.vertices()[0].position,
            mesh.vertices()[0].position
        );
        assert_eq!(round_trip.vertices()[0].color, [11, 22, 33, 255]);
    }

    #[test]
    fn obj_round_trip_preserves_small_positions_normals_and_uvs() {
        for scale in [1e-9, 1.0, 1e9] {
            let vertices = vec![
                Vertex::at(glam::Vec3::new(scale, -scale, scale / 3.0))
                    .with_normal(glam::Vec3::new(0.123_456_79, 0.987_654_3, 1e-7))
                    .with_uv([1e-8, 1.0 / 7.0]),
                Vertex::at(glam::Vec3::new(2.0 * scale, -scale, scale / 3.0))
                    .with_normal(glam::Vec3::Z)
                    .with_uv([0.25, 0.75]),
                Vertex::at(glam::Vec3::new(scale, scale, scale / 3.0))
                    .with_normal(glam::Vec3::Z)
                    .with_uv([0.75, 0.25]),
            ];
            for mesh in [
                Mesh::new_for_preview(None, vertices.clone(), vec![0, 1, 2]).expect("triangle"),
                Mesh::point_cloud(None, vertices),
            ] {
                let mut bytes = Vec::new();
                crate::write::write_mesh(
                    &mut bytes,
                    &mesh,
                    MeshWriteFormat::Obj,
                    MeshWriteOptions::default(),
                )
                .expect("write OBJ");
                let restored = crate::obj::read_shaded(&bytes, crate::MeshShading::AsWritten)
                    .expect("read OBJ");
                assert_eq!(restored.kind(), mesh.kind());
                assert_eq!(restored.indices(), mesh.indices());
                for (actual, expected) in restored.vertices().iter().zip(mesh.vertices()) {
                    assert_eq!(actual.position, expected.position, "scale {scale}");
                    assert_eq!(actual.normal, expected.normal, "scale {scale}");
                    assert_eq!(actual.uv[0], expected.uv[0], "scale {scale}");
                    assert!(
                        (actual.uv[1] - expected.uv[1]).abs() <= f32::EPSILON,
                        "scale {scale}: UV origin conversion"
                    );
                }
            }
        }
    }

    /// Coordinate formatting must preserve every f32 bit, including negative zero.
    #[test]
    fn coordinate_rendering_is_pinned() {
        let mesh = Mesh::new(
            Some("pin".to_string()),
            vec![
                Vertex::at(glam::Vec3::new(0.0, -0.0, 1.0 / 3.0)).with_uv([0.0, 1.0 / 7.0]),
                Vertex::at(glam::Vec3::new(-1.0, 2.123_456_7, -1e-7)),
                Vertex::at(glam::Vec3::new(12_345.679, f32::MIN_POSITIVE, 1.0)),
            ],
            vec![0, 1, 2],
        )
        .expect("pin mesh");
        let mut bytes = Vec::new();
        crate::write::write_mesh(
            &mut bytes,
            &mesh,
            MeshWriteFormat::Obj,
            MeshWriteOptions::default(),
        )
        .expect("write obj");
        let restored =
            crate::obj::read_shaded(&bytes, crate::MeshShading::AsWritten).expect("read OBJ");
        for (actual, expected) in restored.vertices().iter().zip(mesh.vertices()) {
            assert_eq!(
                actual.position.map(f32::to_bits),
                expected.position.map(f32::to_bits)
            );
            assert_eq!(actual.uv[0].to_bits(), expected.uv[0].to_bits());
            assert!((actual.uv[1] - expected.uv[1]).abs() <= f32::EPSILON);
        }
    }
