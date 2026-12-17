//! Mesh BVH build and ray-pick benchmarks.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the fixed benchmark grid casts bounded indices to f32 coordinates and u32 indices"
)]

use std::hint::black_box;

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use glam::Vec3;
use occluview_core::{Mesh, Vertex};

const SIDE: usize = 180;
const SPACING_MM: f32 = 1.0;

fn grid_vertices() -> Vec<Vertex> {
    let mut vertices = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let px = x as f32 * SPACING_MM;
            let py = y as f32 * SPACING_MM;
            vertices.push(Vertex::at(Vec3::new(px, py, 0.0)));
        }
    }
    vertices
}

fn grid_indices() -> Vec<u32> {
    let mut indices = Vec::with_capacity((SIDE - 1) * (SIDE - 1) * 6);
    let index = |x: usize, y: usize| (y * SIDE + x) as u32;
    for y in 0..SIDE - 1 {
        for x in 0..SIDE - 1 {
            indices.extend_from_slice(&[
                index(x, y),
                index(x + 1, y),
                index(x + 1, y + 1),
                index(x, y),
                index(x + 1, y + 1),
                index(x, y + 1),
            ]);
        }
    }
    indices
}

fn bench_bvh_build(c: &mut Criterion) {
    let vertices = grid_vertices();
    let indices = grid_indices();
    bvh_build_benchmark(c, vertices, indices);
}

fn bvh_build_benchmark(c: &mut Criterion, vertices: Vec<Vertex>, indices: Vec<u32>) {
    let origin = Vec3::new(SIDE as f32 * 0.5, SIDE as f32 * 0.5, 10.0);
    let mut group = c.benchmark_group("core");
    group.bench_function(BenchmarkId::new("mesh", "bvh_build_64k_triangles"), |b| {
        b.iter_batched(
            || {
                Mesh::new(
                    Some("bvh-bench".to_string()),
                    vertices.clone(),
                    indices.clone(),
                )
                .ok()
            },
            |mesh| {
                if let Some(mesh) = mesh {
                    mesh.warm_bvh();
                    let _ = black_box(mesh.pick_ray_local(origin, -Vec3::Z, |_| true));
                }
            },
            BatchSize::SmallInput,
        );
    });
    group.finish();
}

fn bench_ray_pick(c: &mut Criterion) {
    let Some(mesh) = Mesh::new(
        Some("pick-bench".to_string()),
        grid_vertices(),
        grid_indices(),
    )
    .ok() else {
        return;
    };
    mesh.warm_bvh();
    let origin = Vec3::new(SIDE as f32 * 0.5, SIDE as f32 * 0.5, 10.0);
    let mut group = c.benchmark_group("core");
    group.bench_function(BenchmarkId::new("mesh", "ray_pick_warm_bvh"), |b| {
        b.iter(|| {
            let _ = black_box(mesh.pick_ray_local(origin, -Vec3::Z, |_| true));
        });
    });
    group.finish();
}

criterion_group!(benches, bench_bvh_build, bench_ray_pick);
criterion_main!(benches);
