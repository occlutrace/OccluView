//! Tests for format dispatch, extension probing and load metadata.

use std::io::Write;

use super::*;
use crate::read::tests::one_triangle_binary_stl;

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

fn one_triangle_glb() -> Vec<u8> {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    let json_pad = (4 - (json.len() % 4)) % 4;
    let total = 12 + 8 + json.len() + json_pad + 8 + bin.len();
    let mut bytes = b"glTF".to_vec();
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.extend_from_slice(&u32::try_from(total).expect("length").to_le_bytes());
    bytes.extend_from_slice(
        &u32::try_from(json.len() + json_pad)
            .expect("length")
            .to_le_bytes(),
    );
    bytes.extend_from_slice(b"JSON");
    bytes.extend_from_slice(json);
    bytes.extend(std::iter::repeat_n(b' ', json_pad));
    bytes.extend_from_slice(&u32::try_from(bin.len()).expect("length").to_le_bytes());
    bytes.extend_from_slice(b"BIN\0");
    bytes.extend_from_slice(&bin);
    bytes
}

#[test]
fn audit_formats_054_2_bom_prefixed_glb_dispatches_like_probe() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(&one_triangle_glb());
    assert_eq!(
        probe_kind("glb", &bytes).expect("the probe ignores a UTF-8 BOM"),
        FormatKind::Gltf
    );
    let mesh = dispatch_by_extension("glb", &bytes)
        .expect("the glTF reader must accept the BOM the probe ignored");
    assert_eq!(mesh.triangle_count(), 1);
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
fn a_bom_prefixed_gltf_json_is_deferred_with_a_glb_export_hint() {
    let json = b"\xef\xbb\xbf{\"asset\":{\"version\":\"2.0\"}}";
    let error = dispatch_by_extension("gltf", json).expect_err(".gltf (JSON) has no reader");
    assert!(matches!(error, FormatError::Deferred { .. }));
    assert!(error.to_string().contains(".glb"), "{error}");
}

#[test]
fn obj_dispatches_and_reads() {
    let obj = b"v 0 0 0 255 128 0\nv 1 0 0 0 255 0\nv 0 1 0 0 0 255\nf 1 2 3\n";
    let mesh = dispatch_by_extension("obj", obj).expect("OBJ should read");
    assert_eq!(mesh.triangle_count(), 1);
    assert!(mesh.has_vertex_colors());
}

#[test]
fn ply_dispatches_and_reads() {
    let ply = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face 0\nproperty list uchar int vertex_indices\nend_header\n1.0 2.0 3.0 255 128 0\n";
    let mesh = dispatch_by_extension("ply", ply).expect("PLY should read");
    assert_eq!(mesh.vertices().len(), 1);
    assert!(mesh.has_vertex_colors());
}

#[test]
fn mislabeled_extension_falls_back_to_magic() {
    let mut header = [0u8; 80];
    let label = b"OccluTrace Native binary STL";
    header[..label.len()].copy_from_slice(label);
    let tri: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let bytes = occluview_core::test_support::binary_stl_with_header(&header, &[tri]);

    let mesh = dispatch_by_extension("ply", &bytes).expect("magic wins over extension");
    assert_eq!(mesh.triangle_count(), 1, "STL content must parse as STL");
}

#[test]
fn unknown_extension_is_unsupported() {
    let res = dispatch_by_extension("xyz", &[0u8; 4]);
    assert!(matches!(res, Err(FormatError::Unsupported)));
}

#[test]
fn refuses_a_ply_header_that_claims_more_vertices_than_the_scene_budget() {
    let bytes = b"ply\nformat ascii 1.0\nelement vertex 1000000000\nproperty float x\nproperty float y\nproperty float z\nelement face 0\nproperty list uchar int vertex_indices\nend_header\n";

    let error = dispatch_by_extension("ply", bytes)
        .expect_err("the count must be checked before a vertex buffer is built");

    assert!(matches!(error, FormatError::MemoryBudgetExceeded { .. }));
}

#[test]
fn dispatch_by_kind_reads_binary_stl() {
    let bytes = one_triangle_binary_stl();
    let mesh = dispatch_by_kind(FormatKind::Stl, &bytes).expect("STL should read");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn dispatch_by_kind_defers_json_gltf_with_a_glb_export_hint() {
    let json = br#"{"asset":{"version":"2.0"}}"#;
    let error = dispatch_by_kind(FormatKind::Gltf, json).expect_err(".gltf (JSON) has no reader");
    assert!(matches!(error, FormatError::Deferred { .. }));
    assert!(
        error.to_string().contains(".glb"),
        "the operator message must offer the .glb export: {error}"
    );
}
