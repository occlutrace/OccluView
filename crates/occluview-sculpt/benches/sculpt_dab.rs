//! Sculpt dab benchmark.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the fixed benchmark grid builds millimeter coordinates from bounded indices"
)]

use std::hint::black_box;

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use glam::DVec3;
use occluview_sculpt::{
    BrushMode, BrushStep, DWELL_FULL_DOSE_MS, SculptRayConstraints, SculptSession,
};

const SIDE: usize = 120;
const SPACING_MM: f64 = 1.0;

fn grid() -> (Vec<f32>, Vec<u32>) {
    let mut verts = Vec::with_capacity(SIDE * SIDE * 3);
    for row in 0..SIDE {
        for column in 0..SIDE {
            verts.extend_from_slice(&[
                (column as f64 * SPACING_MM) as f32,
                (row as f64 * SPACING_MM) as f32,
                0.0,
            ]);
        }
    }
    let mut tris = Vec::with_capacity((SIDE - 1) * (SIDE - 1) * 6);
    let index = |column: usize, row: usize| (row * SIDE + column) as u32;
    for row in 0..SIDE - 1 {
        for column in 0..SIDE - 1 {
            tris.extend_from_slice(&[
                index(column, row),
                index(column + 1, row),
                index(column + 1, row + 1),
                index(column, row),
                index(column + 1, row + 1),
                index(column, row + 1),
            ]);
        }
    }
    (verts, tris)
}

fn bench_dab(c: &mut Criterion) {
    let (verts, tris) = grid();
    let step = BrushStep {
        origin: DVec3::new(SIDE as f64 * 0.5, SIDE as f64 * 0.5, 10.0),
        dir: -DVec3::Z,
        radius: 8.0,
        strength: 0.6,
        mode: BrushMode::Deposit,
        hold: false,
    };
    let mut group = c.benchmark_group("sculpt");
    group.sample_size(10);
    group.warm_up_time(std::time::Duration::from_secs(1));
    group.measurement_time(std::time::Duration::from_secs(10));
    group.bench_function(BenchmarkId::new("dab", "one_deposit_28k_triangles"), |b| {
        b.iter_batched(
            || SculptSession::new(verts.clone(), tris.clone()).ok(),
            |session| {
                if let Some(mut session) = session {
                    session.start_stroke();
                    session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
                    let _ = black_box(
                        session.dab_at_ray_visible(step, SculptRayConstraints::default()),
                    );
                }
            },
            BatchSize::SmallInput,
        );
    });
    group.finish();
}

criterion_group!(benches, bench_dab);
criterion_main!(benches);
