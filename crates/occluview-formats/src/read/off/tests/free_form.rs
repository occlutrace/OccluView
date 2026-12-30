//! Workspace accounting and free-form record layout.

use std::mem::size_of;

use glam::Vec3;

use super::super::*;

#[test]
fn off_workspace_covers_triangle_capacity() {
    use crate::support::memory::{
        vec_capacity_for_pushes, vec_capacity_from, vec_capacity_to_hold,
    };
    use std::fmt::Write as _;

    // A simple concave 100-vertex star forces the ear-clipping branch, which pushes
    // triangles one at a time into a Vec<[usize; 3]> starting from capacity zero.
    const CORNERS: usize = 100;
    let mut text = String::from("OFF\n100 1 0\n");
    for index in 0..CORNERS {
        let angle = std::f64::consts::TAU * index as f64 / CORNERS as f64;
        let radius = if index % 2 == 0 { 2.0 } else { 1.0 };
        let x = (radius * angle.cos()) as f32;
        let y = (radius * angle.sin()) as f32;
        writeln!(text, "{x:.9} {y:.9} 0").expect("vertex line");
    }
    text.push_str("100");
    for index in 0..CORNERS {
        write!(text, " {index}").expect("face index");
    }
    text.push('\n');
    let bytes = text.into_bytes();

    let mesh = read(&bytes).expect("a concave 100-vertex OFF polygon");
    assert_eq!(mesh.triangle_count(), CORNERS - 2);

    let index_capacity =
        vec_capacity_from::<u32>(bounded_capacity::<u32>(CORNERS, bytes.len()), CORNERS);
    let points_capacity = vec_capacity_to_hold::<Vec3>(0, CORNERS);
    let triangles_capacity = vec_capacity_for_pushes::<[usize; 3]>(CORNERS - 2);
    let required = u64::try_from(
        index_capacity * size_of::<u32>()
            + points_capacity * size_of::<Vec3>()
            + triangles_capacity * size_of::<[usize; 3]>(),
    )
    .expect("workspace bytes fit");

    let workspace = triangulation_workspace_bytes(&bytes);
    assert!(
        workspace >= required,
        "OFF workspace {workspace} does not cover the face buffers ({required} bytes)"
    );
}

#[test]
fn off_workspace_charges_reused_buffers_once() {
    // Each face is a 65-corner fan over the same three vertices; the reader creates one
    // FaceTriangulator outside the loop and reuses its cleared points and triangles vectors.
    let mut face = String::from("65");
    for corner in 0..65 {
        face.push(' ');
        face.push_str(&(corner % 3).to_string());
    }
    face.push('\n');
    let padding = format!("# {}\n", "x".repeat(1024));
    let one = format!("OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n{face}{padding}");
    let two = format!("OFF\n3 2 0\n0 0 0\n1 0 0\n0 1 0\n{face}{face}{padding}");

    assert_eq!(
        read(one.as_bytes())
            .expect("one 65-gon face")
            .triangle_count(),
        63
    );
    assert_eq!(
        read(two.as_bytes())
            .expect("two 65-gon faces")
            .triangle_count(),
        126
    );

    let one_workspace = triangulation_workspace_bytes(one.as_bytes());
    let two_workspace = triangulation_workspace_bytes(two.as_bytes());
    assert_eq!(
        two_workspace, one_workspace,
        "a repeated large face must not add its reused buffers again: \
         two faces {two_workspace} vs one face {one_workspace}"
    );
}

#[test]
fn ascii_off_keeps_elements_on_the_counts_line() {
    // The OFF text form is free-format: line breaks matter only before a face colour.
    for text in [
        "OFF 3 1 0 0 0 0 1 0 0 0 1 0 3 0 1 2\n",
        "OFF\n3 1 0 0 0 0 1 0 0 0 1 0 3 0 1 2\n",
    ] {
        let mesh = read(text.as_bytes()).expect("a free-format ASCII OFF");
        assert_eq!(mesh.vertices().len(), 3, "{text:?}");
        assert_eq!(mesh.triangle_count(), 1, "{text:?}");
        assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0], "{text:?}");
    }
}

#[test]
fn binary_off_rejects_oversized_face_color() {
    let mut bytes = b"OFF BINARY\n".to_vec();
    for count in [3_i32, 1, 0] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    for coordinate in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&coordinate.to_be_bytes());
    }
    for value in [3_i32, 0, 1, 2, 5] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    for color in [1.0_f32; 5] {
        bytes.extend_from_slice(&color.to_be_bytes());
    }

    let error = read(&bytes).expect_err("a binary face with 5 colour values is malformed");
    assert!(matches!(error, FormatError::Malformed { .. }), "{error:?}");
}
