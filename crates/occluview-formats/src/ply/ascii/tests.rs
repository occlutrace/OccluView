    use super::*;
    use crate::ply::header::{self, Format};

    fn parse_ascii_fixture(text: &str) -> ParsedHeader<'_> {
        let parsed = header::parse(text.as_bytes()).expect("header parses");
        assert_eq!(parsed.format, Format::Ascii, "test fixture must be ASCII");
        parsed
    }

    const COLORED_TRIANGLE: &str = "ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
element face 1
property list uchar int vertex_indices
end_header
0 0 0 255 0 0
1 0 0 0 255 0
0 1 0 0 0 255
3 0 1 2\n";
    #[test]
    fn a_face_element_before_the_vertices_keeps_its_coordinates() {
        // Legal, if unusual: the corner indices arrive before the vertices
        // they name, so their coordinates have to wait rather than be dropped.
        let text = "ply\nformat ascii 1.0\n\
             element face 1\n\
             property list uchar int vertex_indices\n\
             property list uchar float texcoord\n\
             element vertex 3\n\
             property float x\nproperty float y\nproperty float z\n\
             end_header\n\
             3 0 1 2 6 0 1 1 1 0 0\n\
             0 0 0\n1 0 0\n0 1 0\n";
        let mesh = read_shaded(
            &header::parse(text.as_bytes()).expect("header"),
            crate::MeshShading::Reconstructed,
        )
        .expect("read");

        assert!(mesh.has_uvs(), "the corners' coordinates were dropped");
        assert_eq!(mesh.vertices()[0].uv, [0.0, 0.0]);
        assert_eq!(mesh.vertices()[2].uv, [0.0, 1.0]);
    }

    #[test]
    fn reads_colored_triangle() {
        let parsed = parse_ascii_fixture(COLORED_TRIANGLE);
        let mesh = read(&parsed).expect("valid");
        assert_eq!(mesh.vertices().len(), 3);
        assert_eq!(mesh.triangle_count(), 1);
        assert!(mesh.has_vertex_colors());
        assert_eq!(mesh.vertices()[0].color, [255, 0, 0, 255]);
        assert_eq!(mesh.vertices()[1].color, [0, 255, 0, 255]);
        assert_eq!(mesh.vertices()[2].color, [0, 0, 255, 255]);
    }

    #[test]
    fn fan_triangulates_quads() {
        let ply = "ply
format ascii 1.0
element vertex 4
property float x
property float y
property float z
element face 1
property list uchar int vertex_indices
end_header
0 0 0
1 0 0
1 1 0
0 1 0
4 0 1 2 3\n";
        let parsed = parse_ascii_fixture(ply);
        let mesh = read(&parsed).expect("valid");
        assert_eq!(mesh.triangle_count(), 2);
    }

    #[test]
    fn skips_unknown_vertex_properties() {
        // `confidence` is a non-standard property some scanners add.
        let ply = "ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property float confidence
end_header
1.0 2.0 3.0 0.9\n";
        let parsed = parse_ascii_fixture(ply);
        let mesh = read(&parsed).expect("valid");
        assert_eq!(mesh.vertices().len(), 1);
        assert_eq!(mesh.vertices()[0].position, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn reads_normals_when_present() {
        let ply = "ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property float nx
property float ny
property float nz
end_header
0 0 0 0 0 1\n";
        let parsed = parse_ascii_fixture(ply);
        let mesh = read(&parsed).expect("valid");
        assert_eq!(mesh.vertices()[0].normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn vertices_without_colors_default_white() {
        let ply = "ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
end_header
0 0 0\n";
        let parsed = parse_ascii_fixture(ply);
        let mesh = read(&parsed).expect("valid");
        assert!(!mesh.has_vertex_colors());
        assert_eq!(mesh.vertices()[0].color, [255, 255, 255, 255]);
    }

    #[test]
    fn face_with_texcoord_list_parses() {
        // Two list properties per face: the texcoord list must be consumed or
        // the next row misparses.
        let ply = "ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
element face 2
property list uchar int vertex_indices
property list uchar float texcoord
end_header
0 0 0
1 0 0
0 1 0
3 0 1 2 6 0.0 0.0 1.0 0.0 0.0 1.0
3 0 1 2 6 0.0 0.0 1.0 0.0 0.0 1.0\n";
        let parsed = parse_ascii_fixture(ply);
        let mesh = read(&parsed).expect("multi-list face must parse");
        assert_eq!(mesh.triangle_count(), 2);
    }

    #[test]
    fn position_route_works() {
        let mut fields = VertexFields::default();
        apply_scalar(
            "1.0",
            ScalarType::Float,
            FieldPlan::Position(0),
            &mut fields,
        )
        .unwrap();
        assert_eq!(fields.position[0], 1.0);
    }

    #[test]
    fn color_clamps_out_of_range() {
        let mut fields = VertexFields {
            color: [0; 4],
            ..VertexFields::default()
        };
        apply_scalar("300", ScalarType::Uchar, FieldPlan::Color(0), &mut fields).unwrap();
        assert_eq!(fields.color[0], 255);
    }

    #[test]
    fn uv_route_populates_uv_field() {
        let mut fields = VertexFields::default();
        apply_scalar("0.75", ScalarType::Float, FieldPlan::Uv(0), &mut fields).unwrap();
        apply_scalar("0.25", ScalarType::Float, FieldPlan::Uv(1), &mut fields).unwrap();
        assert_eq!(fields.uv, [0.75, 0.25]);
    }

    #[test]
    fn ply_with_st_vertex_properties_reads_uvs() {
        let ply = b"ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
property float s
property float t
element face 1
property list uchar uint vertex_indices
end_header
0 0 0 0.0 0.0
1 0 0 1.0 0.0
0 1 0 0.0 1.0
3 0 1 2
";
        let mesh = crate::ply::read(ply).expect("PLY should parse");
        assert!(mesh.has_uvs());
        let vs = mesh.vertices();
        assert_eq!(vs[0].uv, [0.0, 1.0]);
        assert_eq!(vs[1].uv, [1.0, 1.0]);
        assert_eq!(vs[2].uv, [0.0, 0.0]);
    }

    /// A header declaring `element vertex u64::MAX` with no property must
    /// be refused before the row loop runs. Each row would consume no token,
    /// so the truncation check is never reached and the loop never ends.
    /// The builder's input budget already stops vertex growth, so the
    /// failure being prevented is the hang.
    #[test]
    fn a_vertex_element_with_no_properties_is_refused_not_allocated() {
        for header in [
            b"ply\nformat ascii 1.0\nelement vertex 18446744073709551615\nend_header\n".to_vec(),
            b"ply\nformat binary_little_endian 1.0\nelement vertex 18446744073709551615\nend_header\n"
                .to_vec(),
        ] {
            let started = std::time::Instant::now();
            let error = crate::ply::read(&header).expect_err("a row that reads nothing is malformed");
            assert!(
                started.elapsed() < std::time::Duration::from_millis(250),
                "the count must be refused, never walked: {error}"
            );
            assert!(
                format!("{error}").contains("no scalar property"),
                "unexpected refusal: {error}"
            );
        }
    }

    /// The guard must not reject a file that simply has no vertices.
    #[test]
    fn an_empty_vertex_element_still_reads() {
        let ply = b"ply\nformat ascii 1.0\nelement vertex 0\nend_header\n";
        let mesh = crate::ply::read(ply).expect("an empty scan is empty, not malformed");
        assert_eq!(mesh.vertices().len(), 0);
    }

    #[test]
    fn an_unknown_scalar_element_with_an_overflowing_token_count_is_malformed() {
        let ply = b"ply\nformat ascii 1.0\nelement edge 18446744073709551615\nproperty float weight\nproperty float confidence\nend_header\n";

        let error = crate::ply::read(ply)
            .expect_err("an unknown element count must be rejected before it can overflow");

        assert!(
            format!("{error}").contains("too many values"),
            "unexpected refusal: {error}"
        );
    }
