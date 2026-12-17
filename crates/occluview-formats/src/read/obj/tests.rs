use super::*;

#[test]
fn obj_refuses_multiple_materials_used_by_faces() {
    let geometry = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";
    for faces in [
        "usemtl first\nf 1 2 3\nusemtl second\nf 1 3 2\n",
        "f 1 2 3\nusemtl second\nf 1 3 2\n",
    ] {
        assert!(
            read(format!("{geometry}{faces}").as_bytes()).is_err(),
            "discarded material partitions"
        );
    }
    assert!(read(format!("{geometry}usemtl unused\nusemtl used\nf 1 2 3\n").as_bytes()).is_ok());
}
