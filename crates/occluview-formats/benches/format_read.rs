//! STL and PLY binary reader benchmarks.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "fixed benchmark fixtures cast bounded grid indices and coordinates"
)]

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use occluview_formats::dispatch::dispatch_by_kind;
use occluview_formats::probe::FormatKind;

const SIDE: usize = 128;

fn triangle_positions() -> Vec<[[f32; 3]; 3]> {
    let mut triangles = Vec::with_capacity((SIDE - 1) * (SIDE - 1) * 2);
    let point = |x: usize, y: usize| [x as f32 * 0.5, y as f32 * 0.5, 0.0];
    for y in 0..SIDE - 1 {
        for x in 0..SIDE - 1 {
            triangles.push([point(x, y), point(x + 1, y), point(x + 1, y + 1)]);
            triangles.push([point(x, y), point(x + 1, y + 1), point(x, y + 1)]);
        }
    }
    triangles
}

fn binary_stl(triangles: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(84 + triangles.len() * 50);
    bytes.extend_from_slice(&[0u8; 80]);
    bytes.extend_from_slice(&(triangles.len() as u32).to_le_bytes());
    for corners in triangles {
        for coordinate in [0.0f32, 0.0, 1.0] {
            bytes.extend_from_slice(&coordinate.to_le_bytes());
        }
        for corner in corners {
            for coordinate in corner {
                bytes.extend_from_slice(&coordinate.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
    }
    bytes
}

fn binary_ply(triangles: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let side = SIDE as u32;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(
        format!(
            "ply\nformat binary_little_endian 1.0\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nelement face {}\nproperty list uchar int vertex_indices\nend_header\n",
            side * side,
            triangles.len()
        )
        .as_bytes(),
    );
    for y in 0..side {
        for x in 0..side {
            for coordinate in [x as f32 * 0.5, y as f32 * 0.5, 0.0f32] {
                bytes.extend_from_slice(&coordinate.to_le_bytes());
            }
        }
    }
    for (triangle_index, _) in triangles.iter().enumerate() {
        let first = (triangle_index / 2) as u32;
        let row = first / (side - 1);
        let column = first % (side - 1);
        let a = row * side + column;
        let b = a + 1;
        let c = a + side + 1;
        let d = a + side;
        let corners = if triangle_index % 2 == 0 {
            [a, b, c]
        } else {
            [a, c, d]
        };
        bytes.push(3);
        for corner in corners {
            bytes.extend_from_slice(&(corner as i32).to_le_bytes());
        }
    }
    bytes
}

fn bench_reads(c: &mut Criterion) {
    let triangles = triangle_positions();
    let stl = binary_stl(&triangles);
    let ply = binary_ply(&triangles);
    let mut group = c.benchmark_group("formats");
    group.bench_function(BenchmarkId::new("stl", "binary_read_32k_triangles"), |b| {
        b.iter(|| {
            drop(black_box(dispatch_by_kind(
                FormatKind::Stl,
                black_box(&stl),
            )));
        });
    });
    group.bench_function(BenchmarkId::new("ply", "binary_read_32k_triangles"), |b| {
        b.iter(|| {
            drop(black_box(dispatch_by_kind(
                FormatKind::Ply,
                black_box(&ply),
            )));
        });
    });
    group.finish();
}

criterion_group!(benches, bench_reads);
criterion_main!(benches);
