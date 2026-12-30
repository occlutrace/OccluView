//! Tests for OBJ materials whose diffuse color is not white.

use super::*;

const PLAIN: &str = "mtllib scan.mtl\nusemtl used\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
const TEXTURED: &str = "mtllib scan.mtl\nusemtl used\nv 0 0 0\nv 1 0 0\nv 0 1 0\n\
    vt 0 1\nvt 1 1\nvt 0 0\nf 1/1 2/2 3/3\n";

fn obj_with_material(obj: &str, properties: &str) -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("scan.obj");
    std::fs::write(&path, obj).expect("OBJ");
    std::fs::write(directory.path().join("atlas.png"), textured_png()).expect("image");
    std::fs::write(
        directory.path().join("scan.mtl"),
        format!("newmtl used\n{properties}\n"),
    )
    .expect("MTL");
    (directory, path)
}

#[test]
fn a_colored_material_opens() {
    for color in ["Kd 0.8 0.8 0.8", "Kd 0.8", "Kd 0 0 0", "Kd xyz 0.3 0.3 0.3"] {
        let (_directory, path) = obj_with_material(PLAIN, color);
        let mesh = crate::dispatch::read_file(&path).expect(color);
        assert_eq!(mesh.triangle_count(), 1, "{color}");
        assert!(!mesh.has_vertex_colors(), "{color} is not scan color");

        let (scene, _) = crate::dispatch::read_files_with_formats(&[path]).expect(color);
        assert!(scene.meshes()[0].ignored_material_color(), "{color}");
    }
}

#[test]
fn a_colored_material_keeps_its_texture() {
    let (_directory, path) = obj_with_material(TEXTURED, "Kd 0.8 0.8 0.8\nmap_Kd atlas.png");
    let mesh = crate::dispatch::read_file(&path).expect("textured OBJ");
    let texture = mesh.texture().expect("texture");
    assert_eq!(texture.rgba(), [255, 0, 0, 255, 0, 0, 255, 255]);
}

#[test]
fn only_the_used_material_color_is_reported() {
    for (properties, ignored) in [
        ("Kd 0.8 0.8 0.8", true),
        ("Kd 1 1 1", false),
        ("Ks 0.5 0.5 0.5", false),
        ("Kd 1\nnewmtl unused\nKd 0.2 0.2 0.2", false),
    ] {
        let (_directory, path) = obj_with_material(PLAIN, properties);
        let loaded = crate::dispatch::read_file_loaded(&path).expect(properties);
        assert_eq!(loaded.material_color_ignored, ignored, "{properties}");
    }
}
