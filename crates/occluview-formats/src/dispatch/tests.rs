    use super::*;
    use crate::SCENE_IMPORT_MEMORY_BUDGET_BYTES;
    use crate::read::tests::one_triangle_binary_stl;
    use std::io::Write;

    fn zip_with_file(path: &str, bytes: &[u8]) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut archive = zip::ZipWriter::new(&mut cursor);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            archive.start_file(path, options).expect("start zip file");
            archive.write_all(bytes).expect("write zip file");
            archive.finish().expect("finish zip file");
        }
        cursor.into_inner()
    }

    #[test]
    fn stl_dispatches_and_reads() {
        let bytes = one_triangle_binary_stl();
        let mesh = dispatch_by_extension("stl", &bytes).expect("STL should read");
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn loaded_dispatch_reports_probed_kind_and_units() {
        use occluview_core::units::{SourceUnit, UnitConfidence};

        let bytes = one_triangle_binary_stl();
        let loaded = dispatch_by_extension_loaded("stl", &bytes, crate::MeshShading::Reconstructed)
            .expect("STL should read");
        assert_eq!(loaded.mesh.triangle_count(), 1);
        assert_eq!(loaded.kind, FormatKind::Stl);
        assert_eq!(loaded.units.declared, SourceUnit::Unitless);
        assert_eq!(loaded.units.scale_to_mm, 1.0);
        assert_eq!(loaded.units.confidence, UnitConfidence::AssumedMillimeters);
    }

    #[test]
    fn a_zip_without_a_reader_is_deferred_with_a_user_facing_message() {
        // Every ZIP reaches the 3MF arm: `probe` classifies the container by
        // its magic, whatever the file is named. The message is shown in the
        // load-failure dialog, so it must name neither an internal crate nor a
        // Rust variant.
        let zip = zip_with_file("[Content_Types].xml", b"<Types/>");
        let error = dispatch_by_extension("zip", &zip)
            .expect_err("a recognized container with no reader must not read");
        assert!(matches!(error, FormatError::Deferred { .. }));
        let message = error.to_string();
        assert!(
            message.contains("3MF"),
            "the operator message must name the format: {message}"
        );
        assert!(
            !message.contains("occluview"),
            "the operator message leaks an internal crate name: {message}"
        );
        assert!(
            !message.contains("Threemf"),
            "the operator message leaks a Rust variant name: {message}"
        );
    }

    #[test]
    fn a_gltf_json_file_is_deferred_with_a_glb_export_hint() {
        // `.gltf` (JSON) is not among the v1 open extensions because the
        // reader accepts only the GLB container. The refusal still has to tell
        // the operator what to do next.
        let error = dispatch_by_extension("gltf", br#"{"asset":{"version":"2.0"}}"#)
            .expect_err(".gltf (JSON) has no reader");
        assert!(matches!(error, FormatError::Deferred { .. }));
        let message = error.to_string();
        assert!(
            message.contains(".glb"),
            "the operator message must offer the .glb export: {message}"
        );
        assert!(
            !message.contains("occluview"),
            "the operator message leaks an internal crate name: {message}"
        );
    }

    #[test]
    fn obj_dispatches_and_reads() {
        // A minimal OBJ with one triangle and vertex colors (dental CAD extension).
        let obj = b"v 0 0 0 255 128 0\nv 1 0 0 0 255 0\nv 0 1 0 0 0 255\nf 1 2 3\n";
        let mesh = dispatch_by_extension("obj", obj).expect("OBJ should read");
        assert_eq!(mesh.triangle_count(), 1);
        assert!(mesh.has_vertex_colors());
    }

    #[test]
    fn ply_dispatches_and_reads() {
        // A minimal ASCII PLY with one colored vertex.
        let ply = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face 0\nproperty list uchar int vertex_indices\nend_header\n1.0 2.0 3.0 255 128 0\n";
        let mesh = dispatch_by_extension("ply", ply).expect("PLY should read");
        assert_eq!(mesh.vertices().len(), 1);
        assert!(mesh.has_vertex_colors());
    }

    #[test]
    fn mislabeled_extension_falls_back_to_magic() {
        // A binary STL renamed to `.ply`: the 80-byte STL header is free-form,
        // so magic must win over the extension.
        let mut header = [0u8; 80];
        let label = b"OccluTrace Native binary STL";
        header[..label.len()].copy_from_slice(label);
        // One triangle: normal +Z, three vertices.
        let tri: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let bytes = occluview_core::test_support::binary_stl_with_header(&header, &[tri]);

        let mesh = dispatch_by_extension("ply", &bytes).expect("magic wins over extension");
        assert_eq!(mesh.triangle_count(), 1, "STL content must parse as STL");
    }

    #[test]
    fn unknown_extension_is_unsupported() {
        let res = dispatch_by_extension("xyz", &[0u8; 4]);
        assert!(matches!(res, Err(FormatError::Unsupported { .. })));
    }

    #[test]
    fn refuses_a_ply_header_that_claims_more_vertices_than_the_scene_budget() {
        let bytes = b"ply\nformat ascii 1.0\nelement vertex 1000000000\nproperty float x\nproperty float y\nproperty float z\nelement face 0\nproperty list uchar int vertex_indices\nend_header\n";

        let error = dispatch_by_extension("ply", bytes)
            .expect_err("the count must be checked before a vertex buffer is built");

        assert!(matches!(error, FormatError::MemoryBudgetExceeded { .. }));
    }

    #[test]
    fn scene_admission_includes_memory_retained_by_existing_layers() {
        let directory = tempfile::tempdir().expect("tempdir");
        let path = directory.path().join("tri.stl");
        std::fs::write(&path, one_triangle_binary_stl()).expect("write STL");

        let error = read_files_with_memory_budget(
            std::slice::from_ref(&path),
            SCENE_IMPORT_MEMORY_BUDGET_BYTES - 1,
        )
        .expect_err("the existing scene and source buffer exceed the budget");

        assert!(matches!(error.1, FormatError::MemoryBudgetExceeded { .. }));
    }
