use super::ear_clip_cap;
use crate::{EditVertex, MeshEditBuffers};

#[test]
fn small_rim_far_from_origin_ear_clips_in_its_own_plane() {
    let positions = [
        [10_000_000.0, 10_000_000.0, 10_000_000.0],
        [10_000_002.0, 10_000_001.0, 9_999_998.0],
        [10_000_004.0, 10_000_003.0, 9_999_995.0],
        [10_000_002.0, 10_000_002.0, 9_999_997.0],
    ];
    let mesh = MeshEditBuffers {
        vertices: positions.map(EditVertex::at).to_vec(),
        ..MeshEditBuffers::default()
    };
    let triangles = ear_clip_cap(&mesh, &[0, 1, 2, 3]).expect("indices are in range");
    assert_eq!(
        triangles.len(),
        2,
        "the non-degenerate rim must ear-clip into two triangles"
    );
}

#[test]
fn small_rim_ear_clips_without_an_absolute_normal_gate() {
    let scale = 1.0e-5_f32;
    let positions = [
        [0.0, 0.0, 0.0],
        [scale, 0.0, 0.0],
        [scale, scale, 0.0],
        [0.0, scale, 0.0],
    ];
    let mesh = MeshEditBuffers {
        vertices: positions.map(EditVertex::at).to_vec(),
        ..MeshEditBuffers::default()
    };
    let triangles = ear_clip_cap(&mesh, &[0, 1, 2, 3]).expect("indices are in range");
    assert_eq!(triangles.len(), 2);
}

#[test]
fn large_rim_ear_clips_at_small_scale() {
    let rim_len = 65usize;
    let radius = 1.0e-5_f32;
    let vertices: Vec<EditVertex> = (0..rim_len)
        .map(|index| {
            let angle = std::f32::consts::TAU * (index as f32) / (rim_len as f32);
            EditVertex::at([radius * angle.cos(), radius * angle.sin(), 0.0])
        })
        .collect();
    let mesh = MeshEditBuffers {
        vertices,
        ..MeshEditBuffers::default()
    };
    let loop_indices: Vec<usize> = (0..rim_len).collect();
    let triangles = ear_clip_cap(&mesh, &loop_indices).expect("indices are in range");
    assert_eq!(triangles.len(), rim_len - 2);
}
