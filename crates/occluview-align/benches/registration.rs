//! Local registration search benchmark.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "benchmark fixtures build bounded grid coordinates from small integer indices"
)]

use std::hint::black_box;
use std::time::Duration;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use glam::{DAffine3, DQuat, DVec3};
use occluview_align::{
    AlignmentInput, CancelFlag, MeshInput, Rigid, SearchControl, SearchProfile, SearchSettings,
    Soup, search_alignment,
};

const U: usize = 80;
const V: usize = 32;

fn surface() -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::with_capacity(U * V * 3);
    for row in 0..V {
        let y = (row as f64 - V as f64 * 0.5) * 0.6;
        for column in 0..U {
            let theta = column as f64 * 0.075;
            let x = 8.0 * theta.cos();
            let z = 3.0 * theta.sin() + 0.35 * (y * 0.7).sin();
            positions.extend_from_slice(&[x as f32, y as f32, z as f32]);
        }
    }
    let mut indices = Vec::with_capacity((U - 1) * (V - 1) * 6);
    let index = |column: usize, row: usize| (row * U + column) as u32;
    for row in 0..V - 1 {
        for column in 0..U - 1 {
            indices.extend_from_slice(&[
                index(column, row),
                index(column + 1, row),
                index(column + 1, row + 1),
                index(column, row),
                index(column + 1, row + 1),
                index(column, row + 1),
            ]);
        }
    }
    (positions, indices)
}

fn transformed(positions: &[f32]) -> Vec<f32> {
    let rotation = DQuat::from_axis_angle(DVec3::new(0.0, 1.0, 0.0), 0.04);
    let translation = DVec3::new(0.35, -0.2, 0.15);
    positions
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|point| {
            let rotated = rotation
                * DVec3::new(
                    f64::from(point[0]),
                    f64::from(point[1]),
                    f64::from(point[2]),
                )
                + translation;
            [rotated.x as f32, rotated.y as f32, rotated.z as f32]
        })
        .collect()
}

fn bench_registration(c: &mut Criterion) {
    let (moving_positions, indices) = surface();
    let fixed_positions = transformed(&moving_positions);
    let seeds = [Rigid::IDENTITY];
    let input = AlignmentInput {
        moving: MeshInput {
            soup: Soup {
                positions: &moving_positions,
                indices: &indices,
                mask: None,
            },
            world_from_local: DAffine3::IDENTITY,
            revision: 0,
        },
        fixed: MeshInput {
            soup: Soup {
                positions: &fixed_positions,
                indices: &indices,
                mask: None,
            },
            world_from_local: DAffine3::IDENTITY,
            revision: 0,
        },
        landmarks: &[],
        seeds: &seeds,
    };
    let settings = SearchSettings::for_profile(SearchProfile::Local);
    let mut group = c.benchmark_group("align");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(10));
    group.bench_function(
        BenchmarkId::new("registration", "local_80x32_surface"),
        |b| {
            b.iter(|| {
                let control = SearchControl::new(CancelFlag::new(), Duration::from_secs(5));
                drop(black_box(search_alignment(
                    black_box(&input),
                    black_box(&settings),
                    &control,
                )));
            });
        },
    );
    group.finish();
}

criterion_group!(benches, bench_registration);
criterion_main!(benches);
