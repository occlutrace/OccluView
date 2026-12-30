//! Tests for companion image discovery and OBJ material handling.

use super::*;
use occluview_core::{MeshTexture, Vertex};

mod companion_images;
mod material_color;

#[test]
fn case_number_in_a_texture_filename_is_preserved() {
    assert_eq!(
        directives(b"map_Kd jaw#123_texture.jpg # note", "map_Kd"),
        ["jaw#123_texture.jpg"]
    );
    assert_eq!(
        directives(b"mtllib \"jaw #123.mtl\" # note", "mtllib"),
        ["jaw #123.mtl"]
    );
}

fn attach_beside(
    mesh: &mut Mesh,
    path: &Path,
    kind: LocateKind,
    bytes: &[u8],
) -> Result<(), FormatError> {
    attach(
        mesh,
        locate(path, kind, bytes)?.image.as_deref().and_then(load),
    );
    Ok(())
}

#[test]
fn obj_file_refuses_unrepresented_used_material_properties() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("scan.obj");
    let obj = b"mtllib scan.mtl\nusemtl used\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3/3\n";
    std::fs::write(&path, obj).expect("OBJ");
    std::fs::write(directory.path().join("scan.png"), textured_png()).expect("image");
    for properties in [
        "map_Kd -s 2 1 1 scan.png",
        "map_Kd -o 0.25 scan.png",
        "map_Kd -clamp on scan.png",
        "map_Kd scan.png\nd 0.5",
        "map_Kd scan.png\nTr 0.5",
        "map_Kd scan.png\nd NaN",
        "map_Kd scan.png\nd -halo 1",
        "map_Kd scan.png\nmap_d scan.png",
    ] {
        std::fs::write(
            directory.path().join("scan.mtl"),
            format!("newmtl unused\nmap_Kd -s 9 unused.png\nnewmtl used\n{properties}\n"),
        )
        .expect("MTL");
        assert!(
            crate::dispatch::read_file(&path).is_err(),
            "silently discarded {properties}"
        );
    }
    std::fs::write(directory.path().join("scan.mtl"), "newmtl unused\nmap_Kd -s 9 unused.png\nnewmtl used\nmap_Kd -s 1 1 1 -o 0 0 0 -t 0 -mm 0 1 scan.png\nKd 1 1 1\nd 1\nTr 0\n").expect("identity MTL");
    let mesh = crate::dispatch::read_file(&path).expect("identity appearance");
    assert!(mesh.texture().is_some());
}

#[test]
fn an_empty_usemtl_clears_the_face_material() {
    assert_eq!(used_face_material(b"usemtl first\nusemtl\nf 1 2 3\n"), None);
}

#[test]
fn unnamed_obj_faces_keep_legacy_companions_after_an_unused_material_switch() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("scan.obj");
    std::fs::write(directory.path().join("scan.png"), textured_png()).expect("image");
    std::fs::write(
        &path,
        b"v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3/3\nusemtl unused\n",
    )
    .expect("OBJ");
    assert!(
        crate::dispatch::read_file(&path)
            .expect("unnamed faces")
            .texture()
            .is_some()
    );
}

#[test]
fn obj_companion_uses_the_faces_material_identity() {
    let directory = tempfile::tempdir().expect("directory");
    for name in ["first.png", "used.png", "scan.png"] {
        std::fs::write(directory.path().join(name), textured_png()).expect("image");
    }
    std::fs::write(
        directory.path().join("scan.mtl"),
        "newmtl first\nmap_Kd first.png\nnewmtl used\nmap_Kd used.png\n",
    )
    .expect("MTL");
    let obj = b"mtllib scan.mtl\nusemtl used\nf 1/1 2/2 3/3\n";
    assert_eq!(
        obj_material(directory.path(), obj)
            .expect("material lookup")
            .image,
        Some(
            directory
                .path()
                .join("used.png")
                .canonicalize()
                .expect("path")
        )
    );
    let missing = b"mtllib scan.mtl\nusemtl absent\nf 1/1 2/2 3/3\n";
    assert!(
        locate(&directory.path().join("scan.obj"), LocateKind::Obj, missing)
            .expect("material lookup")
            .image
            .is_none(),
        "an unrelated atlas must not replace a missing named material"
    );
}

#[test]
fn a_material_library_bom_does_not_hide_its_first_texture() {
    assert_eq!(
        directives(b"\xef\xbb\xbfmap_Kd atlas.png\n", "map_Kd"),
        ["atlas.png"]
    );
}

#[test]
fn extensionless_material_and_image_companions_are_read() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("scan.obj");
    let obj = b"mtllib material\nusemtl scan\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 1\nvt 1 1\nvt 0 0\nf 1/1 2/2 3/3\n";
    std::fs::write(&path, obj).expect("OBJ");
    std::fs::write(
        directory.path().join("material"),
        "newmtl scan\nmap_Kd atlas\n",
    )
    .expect("MTL");
    std::fs::write(directory.path().join("atlas"), textured_png()).expect("image");
    let mesh = crate::dispatch::read_file(&path).expect("extensionless companions");
    let texture = mesh.texture().expect("texture from extensionless image");
    assert_eq!((texture.width(), texture.height()), (2, 1));
    assert_eq!(texture.rgba(), vec![255, 0, 0, 255, 0, 0, 255, 255]);
}

#[cfg(unix)]
#[test]
fn same_stem_images_cannot_escape_through_a_symlink() {
    let directory = tempfile::tempdir().expect("directory");
    let folder = directory.path().join("mesh");
    std::fs::create_dir(&folder).expect("mesh folder");
    let external = directory.path().join("external.png");
    std::fs::write(&external, textured_png()).expect("image");
    std::os::unix::fs::symlink(external, folder.join("scan.png")).expect("link");
    assert!(same_stem_image(&folder.join("scan.obj"), &folder).is_none());
}

#[test]
fn material_images_are_relative_to_their_library_within_the_mesh_folder() {
    let directory = tempfile::tempdir().expect("directory");
    let materials = directory.path().join("materials");
    std::fs::create_dir(&materials).expect("materials directory");
    std::fs::write(materials.join("atlas.png"), textured_png()).expect("nested image");
    std::fs::write(directory.path().join("atlas.png"), textured_png()).expect("root image");
    for (name, expected) in [
        ("atlas.png", materials.join("atlas.png")),
        ("../atlas.png", directory.path().join("atlas.png")),
    ] {
        std::fs::write(materials.join("scan.mtl"), format!("map_Kd {name}\n")).expect("MTL");
        assert_eq!(
            obj_material(directory.path(), b"mtllib materials/scan.mtl\n")
                .expect("material lookup")
                .image,
            Some(expected.canonicalize().expect("image path")),
            "{name}"
        );
    }
}

#[test]
fn material_options_keep_optional_components_out_of_the_filename() {
    for (line, expected) in [
        ("map_Kd -s 2 atlas.png", "atlas.png"),
        (
            "map_Kd -o -1 0 textures/atlas file.png",
            "textures/atlas file.png",
        ),
        ("map_Kd -t 0 -clamp on atlas.png", "atlas.png"),
        ("map_Kd -cc on atlas.png", "atlas.png"),
    ] {
        assert_eq!(directives(line.as_bytes(), "map_Kd"), [expected], "{line}");
    }
}

#[test]
fn a_bom_prefixed_obj_loads_its_named_companion() {
    let directory = tempfile::tempdir().expect("directory");
    std::fs::write(directory.path().join("atlas.png"), textured_png()).expect("image");
    std::fs::write(directory.path().join("atlas.mtl"), "map_Kd atlas.png\n").expect("MTL");
    let bytes = b"\xef\xbb\xbfmtllib atlas.mtl\n\
        v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 1\nvt 1 1\nvt 0 0\nf 1/1 2/2 3/3\n";
    let path = directory.path().join("scan.obj");
    std::fs::write(&path, bytes).expect("OBJ");
    let mesh = crate::dispatch::read_file(&path).expect("valid BOM OBJ");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(
        mesh.texture().expect("named companion").rgba(),
        [255, 0, 0, 255, 0, 0, 255, 255]
    );
}

#[test]
fn a_bom_prefixed_ply_loads_its_named_companion() {
    let directory = tempfile::tempdir().expect("directory");
    std::fs::write(directory.path().join("atlas.png"), textured_png()).expect("image");
    let bytes = b"\xef\xbb\xbfply\nformat ascii 1.0\ncomment TextureFile atlas.png\n\
        element vertex 3\nproperty float x\nproperty float y\nproperty float z\n\
        property float s\nproperty float t\nelement face 1\n\
        property list uchar int vertex_indices\nend_header\n\
        0 0 0 0 1\n1 0 0 1 1\n0 1 0 0 0\n3 0 1 2\n";
    let path = directory.path().join("scan.ply");
    std::fs::write(&path, bytes).expect("PLY");
    let mesh = crate::dispatch::read_file(&path).expect("valid BOM PLY");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(
        mesh.texture().expect("named companion").rgba(),
        [255, 0, 0, 255, 0, 0, 255, 255]
    );
}

fn textured_png() -> Vec<u8> {
    crate::glb_writer::encode_png(&MeshTexture::new(
        2,
        1,
        vec![255, 0, 0, 255, 0, 0, 255, 255],
    ))
    .expect("a PNG")
}

fn triangle() -> Mesh {
    Mesh::new(
        Some("scan".to_string()),
        vec![
            Vertex::at(glam::Vec3::ZERO).with_uv([0.0, 1.0]),
            Vertex::at(glam::Vec3::X).with_uv([1.0, 1.0]),
            Vertex::at(glam::Vec3::Y).with_uv([0.0, 0.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle")
}

fn temp_dir_for(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "occluview-companion-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    drop(std::fs::remove_dir_all(&path));
    std::fs::create_dir_all(&path).expect("a temporary directory");
    path
}

#[test]
fn an_obj_gets_the_image_its_material_library_names() {
    let directory = temp_dir_for("mtl");
    std::fs::write(directory.join("scan.png"), textured_png()).expect("the image");
    std::fs::write(directory.join("scan.mtl"), "newmtl scan\nmap_Kd scan.png\n")
        .expect("the material library");
    let obj =
        b"mtllib scan.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 1\nvt 1 1\nvt 0 0\nf 1/1 2/2 3/3\n";
    let path = directory.join("scan.obj");
    std::fs::write(&path, obj).expect("the obj");

    let mut mesh = triangle();
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");

    let texture = mesh.texture().expect("the texture was found");
    assert_eq!((texture.width(), texture.height()), (2, 1));
    assert_eq!(texture.rgba(), vec![255, 0, 0, 255, 0, 0, 255, 255]);
    drop(std::fs::remove_dir_all(&directory));
}

#[test]
fn an_obj_without_a_usable_library_gets_the_image_beside_it() {
    let directory = temp_dir_for("same-stem");
    std::fs::write(directory.join("scan.tif"), textured_png()).expect("the image");
    let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    let path = directory.join("scan.obj");
    std::fs::write(&path, obj).expect("the obj");

    let mut mesh = triangle();
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");

    assert!(
        mesh.texture().is_none(),
        "JPG is not in the tried list, so nothing is attached"
    );

    std::fs::write(directory.join("scan.jpg"), textured_png()).expect("the image");
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");
    assert!(
        mesh.texture().is_some(),
        "the image beside the mesh is used"
    );
    drop(std::fs::remove_dir_all(&directory));
}

#[test]
fn usemtl_without_faces_keeps_same_stem_companion() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("scan.obj");
    let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl unused\n";
    std::fs::write(&path, obj).expect("OBJ");
    std::fs::write(directory.path().join("scan.png"), textured_png()).expect("image");

    assert_eq!(
        locate(&path, LocateKind::Obj, obj)
            .expect("companion lookup")
            .image,
        Some(
            directory
                .path()
                .join("scan.png")
                .canonicalize()
                .expect("canonical image path")
        )
    );
}

#[test]
fn obj_mtllib_line_with_multiple_libraries() {
    // OBJ allows `mtllib file1 file2`; the second library names the used material.
    let directory = tempfile::tempdir().expect("directory");
    std::fs::write(directory.path().join("atlas.png"), textured_png()).expect("image");
    std::fs::write(
        directory.path().join("first.mtl"),
        "newmtl other\nKd 1 1 1\n",
    )
    .expect("first library");
    std::fs::write(
        directory.path().join("second.mtl"),
        "newmtl used\nmap_Kd atlas.png\n",
    )
    .expect("second library");
    let obj = b"mtllib first.mtl second.mtl\nusemtl used\n\
        v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 1\nvt 1 1\nvt 0 0\nf 1/1 2/2 3/3\n";
    let path = directory.path().join("scan.obj");
    std::fs::write(&path, obj).expect("OBJ");

    let mesh = crate::dispatch::read_file(&path).expect("a valid OBJ with two libraries");
    assert!(
        mesh.texture().is_some(),
        "the texture named by the second mtllib file must attach"
    );
}

#[test]
fn an_unquoted_mtllib_name_with_spaces_still_attaches_its_texture() {
    let directory = tempfile::tempdir().expect("directory");
    std::fs::write(directory.path().join("atlas.png"), textured_png()).expect("image");
    std::fs::write(
        directory.path().join("upper jaw scan.mtl"),
        "newmtl used\nmap_Kd atlas.png\n",
    )
    .expect("library");
    let obj = b"mtllib upper jaw scan.mtl\nusemtl used\n\
        v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 1\nvt 1 1\nvt 0 0\nf 1/1 2/2 3/3\n";
    let path = directory.path().join("export.obj");
    std::fs::write(&path, obj).expect("OBJ");

    let mesh = crate::dispatch::read_file(&path).expect("a valid OBJ");
    assert!(mesh.texture().is_some());
}

#[test]
fn single_component_kd_white_is_identity() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("scan.obj");
    let obj = b"mtllib scan.mtl\nusemtl used\nv 0 0 0\nv 1 0 0\nv 0 1 0\n\
        vt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3/3\n";
    std::fs::write(&path, obj).expect("OBJ");
    std::fs::write(directory.path().join("scan.png"), textured_png()).expect("image");
    std::fs::write(
        directory.path().join("scan.mtl"),
        "newmtl used\nKd 1\nmap_Kd scan.png\n",
    )
    .expect("MTL");

    let mesh = crate::dispatch::read_file(&path)
        .expect("MTL allows omitting g and b, so Kd 1 is white and preserves appearance");
    assert!(mesh.texture().is_some());
}
