//! Tests for companion image discovery and OBJ material handling.

use super::*;
use occluview_core::{MeshTexture, Vertex};
use std::fmt::Write as _;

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
    attach(mesh, find(path, kind, bytes)?);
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
        "map_Kd scan.png\nKd 0.5 1 1",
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
        material_image(directory.path(), obj).expect("material lookup"),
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
    assert_eq!((texture.width, texture.height), (2, 1));
    assert_eq!(texture.rgba, vec![255, 0, 0, 255, 0, 0, 255, 255]);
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
            material_image(directory.path(), b"mtllib materials/scan.mtl\n")
                .expect("material lookup"),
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
        mesh.texture().expect("named companion").rgba,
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
        mesh.texture().expect("named companion").rgba,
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
    let _ = std::fs::remove_dir_all(&path);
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
    assert_eq!((texture.width, texture.height), (2, 1));
    assert_eq!(texture.rgba, vec![255, 0, 0, 255, 0, 0, 255, 255]);
    let _ = std::fs::remove_dir_all(&directory);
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
    let _ = std::fs::remove_dir_all(&directory);
}

/// A scanner-style PLY: vertex colours, a named texture, and one seam.
fn seamed_ply(texture: &str) -> Vec<u8> {
    format!(
        "ply\nformat ascii 1.0\ncomment TextureFile {texture}\n\
         element vertex 4\nproperty float x\nproperty float y\nproperty float z\n\
         property uchar red\nproperty uchar green\nproperty uchar blue\n\
         element face 2\nproperty list uchar int vertex_indices\n\
         property list uchar float texcoord\nend_header\n\
         0 0 0 10 20 30\n1 0 0 10 20 30\n0 1 0 10 20 30\n1 1 0 10 20 30\n\
         3 0 1 2 6 0 0 1 0 0 1\n3 0 2 3 6 0.5 0.5 0 1 1 1\n"
    )
    .into_bytes()
}

#[test]
fn a_seamed_ply_is_split_only_when_its_picture_is_beside_it() {
    let directory = temp_dir_for("ply-seams");
    let path = directory.join("scan.ply");
    std::fs::write(&path, seamed_ply("atlas.png")).expect("the ply");

    let bare = crate::read::read_file_loaded_shaded(&path, crate::MeshShading::Reconstructed)
        .expect("a scan without its picture still opens")
        .mesh;
    assert_eq!(bare.vertices().len(), 4, "no picture, no copies");
    assert_eq!(bare.triangle_count(), 2);
    assert!(bare.texture().is_none());
    assert_eq!(bare.vertices()[0].color, [10, 20, 30, 255], "colour stays");

    std::fs::write(directory.join("atlas.png"), textured_png()).expect("the image");
    let textured = crate::read::read_file_loaded_shaded(&path, crate::MeshShading::Reconstructed)
        .expect("a scan with its picture opens")
        .mesh;
    assert_eq!(textured.vertices().len(), 5, "the seam copied one vertex");
    assert_eq!(textured.triangle_count(), 2);
    assert!(textured.texture().is_some());
    assert!(
        textured
            .vertices()
            .iter()
            .all(|vertex| vertex.color == [10, 20, 30, 255]),
        "a copy carries the colour of its source"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_ply_without_a_texture_file_header_uses_the_same_stem_image() {
    let directory = temp_dir_for("ply-same-stem");
    std::fs::write(directory.join("scan.png"), textured_png()).expect("the image");
    let header = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\n\
                  property float y\nproperty float z\nend_header\n0 0 0\n1 0 0\n0 1 0\n";
    let path = directory.join("scan.ply");
    std::fs::write(&path, header).expect("the ply");

    let mut mesh = triangle();
    attach_beside(&mut mesh, &path, LocateKind::Ply, header.as_bytes())
        .expect("companion attachment");
    assert!(
        mesh.texture().is_some(),
        "a PLY without a TextureFile uses the same-stem image"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_ply_gets_the_image_its_header_names() {
    let directory = temp_dir_for("ply");
    std::fs::write(directory.join("atlas.png"), textured_png()).expect("the image");
    let mut header = String::from(
        "ply\nformat ascii 1.0\ncomment TextureFile atlas.png\nelement vertex 3\n\
         property float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n1 0 0\n0 1 0\n",
    );
    let path = directory.join("scan.ply");
    std::fs::write(&path, &header).expect("the ply");

    let mut mesh = triangle();
    attach_beside(&mut mesh, &path, LocateKind::Ply, header.as_bytes())
        .expect("companion attachment");
    assert!(mesh.texture().is_some(), "the named image is used");

    header = header.replace("comment TextureFile atlas.png\n", "");
    let mut untextured = triangle();
    attach_beside(&mut untextured, &path, LocateKind::Ply, header.as_bytes())
        .expect("companion attachment");
    assert!(untextured.texture().is_none());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_mesh_without_coordinates_is_not_given_an_image() {
    let directory = temp_dir_for("no-uvs");
    std::fs::write(directory.join("scan.png"), textured_png()).expect("the image");
    let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    let path = directory.join("scan.obj");
    std::fs::write(&path, obj).expect("the obj");

    let mut mesh = Mesh::new(
        Some("scan".to_string()),
        vec![
            Vertex::at(glam::Vec3::ZERO),
            Vertex::at(glam::Vec3::X),
            Vertex::at(glam::Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle without coordinates");
    assert!(!mesh.has_uvs());

    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");

    assert!(
        mesh.texture().is_none(),
        "an image no coordinate can sample must not be attached"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_first_library_with_an_image_wins() {
    let directory = temp_dir_for("several");
    std::fs::write(directory.join("atlas.png"), textured_png()).expect("the image");
    std::fs::write(directory.join("first.mtl"), "newmtl a\nKd 1 1 1\n").expect("the first library");
    std::fs::write(
        directory.join("second.mtl"),
        "newmtl b\nmap_Kd missing.png\nnewmtl c\nmap_Kd atlas.png\n",
    )
    .expect("the second library");
    let obj = b"mtllib first.mtl\nmtllib second.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 1\nvt 1 1\nvt 0 0\nf 1/1 2/2 3/3\n";
    let path = directory.join("scan.obj");
    std::fs::write(&path, obj).expect("the obj");

    let mut mesh = triangle();
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");

    assert!(
        mesh.texture().is_some(),
        "a library later in the list still carries the image"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_non_utf8_material_library_does_not_hide_a_later_image() {
    let directory = tempfile::tempdir().expect("directory");
    std::fs::write(directory.path().join("atlas.png"), textured_png()).expect("image");
    std::fs::write(
        directory.path().join("bad.mtl"),
        b"newmtl used\nmap_Kd atlas.png\n\xff\n",
    )
    .expect("bad MTL");
    std::fs::write(
        directory.path().join("good.mtl"),
        "newmtl used\nmap_Kd atlas.png\n",
    )
    .expect("good MTL");
    assert!(
        material_image(
            directory.path(),
            b"mtllib bad.mtl\nmtllib good.mtl\nusemtl used\nf 1/1 2/2 3/3\n"
        )
        .expect("lookup")
        .is_some(),
        "a malformed library must not hide a later image"
    );
}

#[test]
fn an_image_outside_the_mesh_folder_is_refused() {
    let directory = temp_dir_for("escape");
    let elsewhere = directory.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("a folder");
    std::fs::write(elsewhere.join("secret.png"), textured_png()).expect("the image");
    let obj = b"mtllib scan.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    std::fs::write(
        directory.join("scan.mtl"),
        "newmtl scan\nmap_Kd ../elsewhere/secret.png\n",
    )
    .expect("the material library");
    let path = directory.join("scan.obj");
    std::fs::write(&path, obj).expect("the obj");

    let mut mesh = triangle();
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");

    assert!(
        mesh.texture().is_none(),
        "a line inside the mesh must not read a file outside its folder"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_missing_or_unreadable_image_is_not_an_error() {
    let directory = temp_dir_for("missing");
    let obj = b"mtllib scan.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    std::fs::write(directory.join("scan.mtl"), "newmtl scan\nmap_Kd gone.png\n")
        .expect("the material library");
    let path = directory.join("scan.obj");
    std::fs::write(&path, obj).expect("the obj");

    let mut mesh = triangle();
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");
    assert!(mesh.texture().is_none());

    std::fs::write(directory.join("gone.png"), b"not an image").expect("the file");
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");
    assert!(mesh.texture().is_none());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_material_library_is_read_for_the_image_and_nothing_else() {
    let mtl = b"newmtl scan\nmap_Kd -s 1 1 1 -o 0 0 0 textures/atlas file.png\n";
    assert_eq!(
        directives(mtl, "map_Kd"),
        vec!["textures/atlas file.png".to_string()]
    );
    assert!(directives(b"newmtl scan\n", "map_Kd").is_empty());
    assert!(
        directives(b"mtllibfoo bar.mtl\n", "mtllib").is_empty(),
        "a keyword must not match a longer word"
    );
}

#[test]
fn material_library_lookups_stop_after_the_cap() {
    let directory = tempfile::tempdir().expect("directory");
    std::fs::write(directory.path().join("atlas.png"), textured_png()).expect("image");
    std::fs::write(
        directory.path().join("cap.mtl"),
        "newmtl used\nmap_Kd atlas.png\n",
    )
    .expect("MTL");
    let mut within_cap = String::new();
    for index in 0..MAX_MATERIAL_LIBRARIES - 1 {
        let _ = writeln!(within_cap, "mtllib missing{index}.mtl");
    }
    within_cap.push_str("mtllib cap.mtl\n");
    assert!(
        material_image(directory.path(), within_cap.as_bytes())
            .expect("lookup")
            .is_some(),
        "the library at the cap must be read"
    );
    let mut past_cap = String::new();
    for index in 0..MAX_MATERIAL_LIBRARIES {
        let _ = writeln!(past_cap, "mtllib missing{index}.mtl");
    }
    past_cap.push_str("mtllib cap.mtl\n");
    assert!(
        material_image(directory.path(), past_cap.as_bytes())
            .expect("lookup")
            .is_none(),
        "a library past the cap must not be read"
    );
}

#[test]
fn two_same_stem_images_attach_none() {
    let directory = tempfile::tempdir().expect("directory");
    std::fs::write(directory.path().join("scan.png"), textured_png()).expect("PNG");
    std::fs::write(directory.path().join("scan.jpg"), textured_png()).expect("JPG");
    let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    let path = directory.path().join("scan.obj");
    std::fs::write(&path, obj).expect("OBJ");

    let mut mesh = triangle();
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");
    assert!(
        mesh.texture().is_none(),
        "two matching images must not be guessed"
    );

    std::fs::remove_file(directory.path().join("scan.jpg")).expect("remove JPG");
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");
    assert!(mesh.texture().is_some(), "one matching image is used");
}

#[test]
fn a_texture_suffixed_image_is_matched_case_insensitively() {
    let directory = tempfile::tempdir().expect("directory");
    std::fs::write(directory.path().join("Scan_Texture.PNG"), textured_png()).expect("PNG");
    let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    let path = directory.path().join("scan.obj");
    std::fs::write(&path, obj).expect("OBJ");

    let mut mesh = triangle();
    attach_beside(&mut mesh, &path, LocateKind::Obj, obj).expect("companion attachment");
    assert!(
        mesh.texture().is_some(),
        "the `_texture` suffix must match the mesh stem"
    );
}

#[cfg(unix)]
#[test]
fn a_material_library_symlinked_outside_the_mesh_folder_is_ignored() {
    let directory = tempfile::tempdir().expect("directory");
    let mesh = directory.path().join("mesh");
    std::fs::create_dir(&mesh).expect("mesh folder");
    let outside = tempfile::tempdir().expect("outside directory");
    let secret = outside.path().join("secret.mtl");
    std::fs::write(&secret, "newmtl scan\nKd 0.5 1 1\n").expect("MTL");
    std::os::unix::fs::symlink(&secret, mesh.join("scan.mtl")).expect("link");
    let obj = b"mtllib scan.mtl\nusemtl scan\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    assert!(
        material_image(&mesh, obj)
            .expect("material lookup")
            .is_none(),
        "a library symlinked outside the mesh folder must not be read"
    );
}

#[test]
fn a_ply_texture_file_outside_the_mesh_folder_is_refused() {
    let directory = tempfile::tempdir().expect("directory");
    let folder = directory.path().join("mesh");
    std::fs::create_dir(&folder).expect("mesh folder");
    std::fs::write(directory.path().join("secret.png"), textured_png()).expect("outside image");
    let path = folder.join("scan.ply");
    let bytes = seamed_ply("../secret.png");
    assert!(
        locate(&path, LocateKind::Ply, &bytes)
            .expect("lookup")
            .is_none(),
        "a PLY TextureFile must not read outside the mesh folder"
    );
}

#[test]
fn a_long_option_list_is_stripped_without_quadratic_removal() {
    let line = format!("map_Kd {}atlas.png", "-unknown ".repeat(200_000));
    let started = std::time::Instant::now();
    assert_eq!(directives(line.as_bytes(), "map_Kd"), ["atlas.png"]);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "stripping options took {:?}",
        started.elapsed()
    );
}
