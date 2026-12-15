use occluview_core::{Mesh, MeshTexture, Vertex};

use super::{baked_colors, sample_bilinear};
use crate::write::MeshWriteOptions;

/// A UV outside the atlas clamps to the edge, matching the renderer.
#[test]
fn a_uv_outside_the_atlas_clamps_to_the_edge() {
    let texture = MeshTexture::new(
        2,
        2,
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
    );
    assert_eq!(sample_bilinear(&texture, [-1.0, -1.0]), [1, 2, 3, 4]);
    assert_eq!(sample_bilinear(&texture, [2.0, 2.0]), [13, 14, 15, 16]);
    assert_eq!(sample_bilinear(&texture, [0.0, 0.0]), [1, 2, 3, 4]);
    assert_eq!(sample_bilinear(&texture, [0.25, 0.25]), [1, 2, 3, 4]);
    assert_eq!(sample_bilinear(&texture, [0.75, 0.75]), [13, 14, 15, 16]);
}

/// A 2x2 atlas at (0.375, 0.625) pins axis-to-fraction assignment.
#[test]
fn both_axes_use_their_own_fraction() {
    let texture = MeshTexture::new(
        2,
        2,
        vec![
            0, 0, 0, 255, 200, 200, 200, 255, 100, 100, 100, 255, 255, 255, 255, 255,
        ],
    );
    assert_eq!(
        sample_bilinear(&texture, [0.375, 0.625]),
        [117, 117, 117, 255]
    );
}

#[test]
fn a_non_finite_uv_is_neutral_white() {
    let texture = MeshTexture::new(1, 1, vec![9, 8, 7, 6]);
    assert_eq!(
        sample_bilinear(&texture, [f32::NAN, 0.0]),
        [255, 255, 255, 255]
    );
    assert_eq!(
        sample_bilinear(&texture, [0.0, f32::INFINITY]),
        [255, 255, 255, 255]
    );
}

#[test]
fn baking_requires_the_color_and_texture_options() {
    let mut mesh = Mesh::new(
        Some("arch".to_string()),
        vec![
            Vertex::at(glam::Vec3::ZERO).with_uv([0.0, 0.0]),
            Vertex::at(glam::Vec3::X).with_uv([1.0, 0.0]),
            Vertex::at(glam::Vec3::Y).with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle mesh");
    mesh.set_texture(MeshTexture::new(1, 1, vec![9, 8, 7, 6]));

    assert!(baked_colors(&mesh, &MeshWriteOptions::default()).is_some());
    for options in [
        MeshWriteOptions {
            include_vertex_colors: false,
            ..Default::default()
        },
        MeshWriteOptions {
            include_texture: false,
            ..Default::default()
        },
    ] {
        assert!(baked_colors(&mesh, &options).is_none(), "{options:?}");
    }
}

#[test]
fn baking_requires_uvs_and_at_least_one_face() {
    let texture = MeshTexture::new(1, 1, vec![9, 8, 7, 6]);
    let mut without_faces = Mesh::new(
        Some("unindexed".to_string()),
        vec![
            Vertex::at(glam::Vec3::ZERO).with_uv([0.0, 0.0]),
            Vertex::at(glam::Vec3::X).with_uv([1.0, 0.0]),
            Vertex::at(glam::Vec3::Y).with_uv([0.0, 1.0]),
        ],
        Vec::new(),
    )
    .expect("vertices without faces");
    without_faces.set_texture(texture.clone());
    assert!(
        baked_colors(&without_faces, &MeshWriteOptions::default()).is_none(),
        "a mesh without faces has no surface to color"
    );

    let mut without_uvs = Mesh::new(
        Some("plain".to_string()),
        vec![
            Vertex::at(glam::Vec3::ZERO),
            Vertex::at(glam::Vec3::X),
            Vertex::at(glam::Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle mesh");
    without_uvs.set_texture(texture);
    assert!(
        baked_colors(&without_uvs, &MeshWriteOptions::default()).is_none(),
        "there are no coordinates to sample"
    );
}

#[test]
fn a_zero_sized_texture_is_not_baked_and_samples_white() {
    let mut mesh = Mesh::new(
        Some("arch".to_string()),
        vec![
            Vertex::at(glam::Vec3::ZERO).with_uv([0.0, 0.0]),
            Vertex::at(glam::Vec3::X).with_uv([1.0, 0.0]),
            Vertex::at(glam::Vec3::Y).with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle mesh");
    for texture in [
        MeshTexture::new(0, 1, Vec::new()),
        MeshTexture::new(1, 0, Vec::new()),
    ] {
        mesh.set_texture(texture.clone());
        assert!(
            baked_colors(&mesh, &MeshWriteOptions::default()).is_none(),
            "zero-sized {texture:?} must not bake"
        );
        assert_eq!(
            sample_bilinear(&texture, [0.5, 0.5]),
            [255, 255, 255, 255],
            "zero-sized {texture:?} samples white"
        );
    }
}
