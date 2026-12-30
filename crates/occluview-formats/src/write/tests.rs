//! Tests for writer preflight validation shared by the export formats.

use glam::Vec3;
use occluview_core::{Mesh, MeshTexture, Vertex};

use super::{MeshWriteFormat, MeshWriteOptions, MeshWriteWarning, write_mesh};

#[test]
fn baked_export_ignores_uvs_it_does_not_write() {
    let mut mesh = Mesh::new(
        Some("baked".to_string()),
        vec![
            Vertex::at(Vec3::ZERO).with_uv([f32::NAN, 0.0]),
            Vertex::at(Vec3::X).with_uv([1.0, 0.0]),
            Vertex::at(Vec3::Y).with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle mesh");
    mesh.set_texture(MeshTexture::white_1x1());

    for write_format in [MeshWriteFormat::Obj, MeshWriteFormat::PlyBinaryLittleEndian] {
        let mut bytes = Vec::new();
        let report = write_mesh(&mut bytes, &mesh, write_format, MeshWriteOptions::default())
            .expect("the atlas is baked into vertex colors, so the invalid UV is never written");
        assert!(report.warnings.contains(&MeshWriteWarning::UvsNotWritten));
        assert!(!bytes.is_empty());
    }
}
