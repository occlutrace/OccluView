//! Companion image discovery tests: PLY texture headers, same-stem images and bounds.

use super::super::*;
use super::{attach_beside, temp_dir_for, textured_png, triangle};

use occluview_core::{Mesh, Vertex};
use std::fmt::Write as _;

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
    drop(std::fs::remove_dir_all(&directory));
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
    drop(std::fs::remove_dir_all(&directory));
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
    drop(std::fs::remove_dir_all(&directory));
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
    drop(std::fs::remove_dir_all(&directory));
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
    drop(std::fs::remove_dir_all(&directory));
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
        obj_material(
            directory.path(),
            b"mtllib bad.mtl\nmtllib good.mtl\nusemtl used\nf 1/1 2/2 3/3\n"
        )
        .expect("lookup")
        .image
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
    drop(std::fs::remove_dir_all(&directory));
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
    drop(std::fs::remove_dir_all(&directory));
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
        let _ignored = writeln!(within_cap, "mtllib missing{index}.mtl");
    }
    within_cap.push_str("mtllib cap.mtl\n");
    assert!(
        obj_material(directory.path(), within_cap.as_bytes())
            .expect("lookup")
            .image
            .is_some(),
        "the library at the cap must be read"
    );
    let mut past_cap = String::new();
    for index in 0..MAX_MATERIAL_LIBRARIES {
        let _ignored = writeln!(past_cap, "mtllib missing{index}.mtl");
    }
    past_cap.push_str("mtllib cap.mtl\n");
    assert!(
        obj_material(directory.path(), past_cap.as_bytes())
            .expect("lookup")
            .image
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
        obj_material(&mesh, obj)
            .expect("material lookup")
            .image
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
            .image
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
