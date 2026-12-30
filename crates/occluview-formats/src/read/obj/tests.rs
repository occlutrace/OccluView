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

#[test]
fn obj_estimate_covers_face_scratch_buffers() {
    use crate::support::memory::{
        vec_capacity_for_pushes, vec_capacity_from, vec_capacity_to_hold,
    };
    use std::fmt::Write as _;
    use std::mem::size_of;

    // A convex 65-gon: the fan triangulation produces 63 triangles.
    const CORNERS: usize = 65;
    let mut text = String::new();
    for index in 0..CORNERS {
        let value = index * index;
        writeln!(text, "v {index} {value} 0").expect("vertex line");
    }
    text.push('f');
    for index in 1..=CORNERS {
        write!(text, " {index}").expect("face index");
    }
    text.push('\n');
    let bytes = text.into_bytes();

    let mesh = read(&bytes).expect("a convex 65-gon OBJ");
    assert_eq!(mesh.triangle_count(), CORNERS - 2);

    let positions_capacity = vec_capacity_for_pushes::<Vec3>(CORNERS);
    let colors_capacity = vec_capacity_for_pushes::<[u8; 4]>(CORNERS);
    let face_vertices_capacity = vec_capacity_from::<u32>(4, CORNERS);
    let face_points_capacity = vec_capacity_from::<Vec3>(4, CORNERS);
    let builder_vertices_capacity = vec_capacity_for_pushes::<occluview_core::Vertex>(CORNERS);
    let builder_indices_capacity = vec_capacity_from::<u32>(0, (CORNERS - 2) * 3);
    let triangles_capacity = vec_capacity_to_hold::<[usize; 3]>(0, CORNERS - 2);
    let buffers = positions_capacity * size_of::<Vec3>()
        + colors_capacity * size_of::<[u8; 4]>()
        + face_vertices_capacity * size_of::<u32>()
        + face_points_capacity * size_of::<Vec3>()
        + builder_vertices_capacity * size_of::<occluview_core::Vertex>()
        + builder_indices_capacity * size_of::<u32>()
        + triangles_capacity * size_of::<[usize; 3]>();
    let held_bytes = u64::try_from(bytes.len()).expect("length fits");
    let buffers = u64::try_from(buffers).expect("buffer bytes fit");

    let estimate = estimate_peak_bytes(&bytes);
    assert!(
        estimate >= held_bytes + buffers,
        "OBJ estimate {estimate} does not cover the held file plus its face scratch and \
         triangulation buffers ({} bytes)",
        held_bytes + buffers
    );
}
