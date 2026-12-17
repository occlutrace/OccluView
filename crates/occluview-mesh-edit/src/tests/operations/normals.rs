//! Normal recomputation tests for mesh edit operations.

use super::*;

#[test]
fn explicit_normal_recompute_overwrites_stale_valid_normals() {
    let mut vertices = vec![
        EditVertex {
            normal: [1.0, 0.0, 0.0],
            ..v([0.0, 0.0, 0.0])
        },
        EditVertex {
            normal: [0.0, 1.0, 0.0],
            ..v([1.0, 0.0, 0.0])
        },
        EditVertex {
            normal: [1.0, 1.0, 0.0],
            ..v([0.0, 1.0, 0.0])
        },
    ];

    recompute_all_normals(&mut vertices, &[0, 1, 2]).expect("normals recompute");

    for vertex in vertices {
        assert_eq!(vertex.normal, [0.0, 0.0, 1.0]);
    }
}

/// Coincident vertices, each with its own incident triangle and normal.
fn coincident_group_mesh(group: usize) -> (Vec<EditVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(group * 3);
    let mut indices = Vec::with_capacity(group * 3);
    for i in 0..group {
        let angle = i as f32 * 0.0001;
        let spread = i as f32 * 0.001;
        let mut shared = v([0.0, 0.0, 0.0]);
        shared.normal = [angle.cos(), angle.sin(), 0.0];
        for (corner, position) in [[0.0, 0.0, 0.0], [1.0, spread, 0.0], [2.0, spread, 0.0]]
            .into_iter()
            .enumerate()
        {
            let mut vertex = v(position);
            if corner == 0 {
                vertex = shared;
            }
            indices.push(u32::try_from(vertices.len()).expect("index fits"));
            vertices.push(vertex);
        }
    }
    (vertices, indices)
}

#[test]
fn a_huge_coincident_vertex_group_keeps_finite_normals() {
    let (mut vertices, indices) = coincident_group_mesh(20_000);
    recompute_all_normals(&mut vertices, &indices).expect("valid mesh");
    for vertex in &vertices {
        let normal = glam::Vec3::from_array(vertex.normal);
        assert!(
            normal.is_finite(),
            "every vertex should keep a finite normal, got {normal:?}"
        );
    }
}

/// Wall-clock smoke test, ignored by default.
/// Fails if the duplicate-normal pass turns quadratic.
#[test]
#[ignore = "wall-clock smoke: run deliberately, on a quiet machine"]
fn a_huge_coincident_vertex_group_stays_linear_perf_smoke() {
    let (mut vertices, indices) = coincident_group_mesh(20_000);
    let started = std::time::Instant::now();
    recompute_all_normals(&mut vertices, &indices).expect("valid mesh");
    let elapsed = started.elapsed();

    assert!(
        elapsed < std::time::Duration::from_millis(300),
        "coincident-group normal smoothing took {elapsed:?} on the edit path; \
         it is quadratic again"
    );
}
