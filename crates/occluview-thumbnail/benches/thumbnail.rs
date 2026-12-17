//! Thumbnail CPU-path benchmarks: fast decoders, format inference and placeholder.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "fixed benchmark fixtures convert bounded grid and triangle counts"
)]

use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Duration;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use occluview_formats::FormatKind;
use occluview_thumbnail::fast_thumb::try_read_fast_thumbnail_mesh_for_kind;
use occluview_thumbnail::thumbnail_format::infer_thumbnail_format;
use occluview_thumbnail::{PlaceholderKind, ThumbnailSpec, placeholder_thumbnail_kind};

const STL_SIDE: usize = 160;
const OBJ_SIDE: usize = 64;
const PLACEHOLDER_SIZE_PX: u16 = 128;

fn push_stl_facet(bytes: &mut Vec<u8>, a: [f32; 3], b: [f32; 3], c: [f32; 3]) {
    for value in [0.0_f32, 0.0, 1.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for corner in [a, b, c] {
        for coordinate in corner {
            bytes.extend_from_slice(&coordinate.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0_u16.to_le_bytes());
}

fn binary_stl_grid(side: usize, spacing_mm: f32) -> Vec<u8> {
    let triangle_count = (side - 1) * (side - 1) * 2;
    let mut bytes = Vec::with_capacity(84 + triangle_count * 50);
    bytes.extend_from_slice(&[0_u8; 80]);
    bytes.extend_from_slice(
        &u32::try_from(triangle_count)
            .unwrap_or(u32::MAX)
            .to_le_bytes(),
    );
    let point = |column: usize, row: usize| -> [f32; 3] {
        [column as f32 * spacing_mm, 0.0, row as f32 * spacing_mm]
    };
    for row in 0..side - 1 {
        for column in 0..side - 1 {
            let a = point(column, row);
            let b = point(column + 1, row);
            let c = point(column + 1, row + 1);
            let d = point(column, row + 1);
            push_stl_facet(&mut bytes, a, b, c);
            push_stl_facet(&mut bytes, a, c, d);
        }
    }
    bytes
}

fn obj_grid(side: usize, spacing_mm: f32) -> Vec<u8> {
    let mut text = String::new();
    for row in 0..side {
        for column in 0..side {
            let x = column as f32 * spacing_mm;
            let y = row as f32 * spacing_mm;
            let z = 0.15 * (x * 0.1).sin();
            writeln!(text, "v {x} {y} {z}").unwrap_or(());
        }
    }
    for row in 0..side - 1 {
        for column in 0..side - 1 {
            let a = row * side + column + 1;
            let b = a + 1;
            let c = a + side;
            let d = c + 1;
            writeln!(text, "f {a} {b} {d}\nf {a} {d} {c}").unwrap_or(());
        }
    }
    text.into_bytes()
}

fn format_samples() -> Vec<(&'static str, Vec<u8>)> {
    let stl = binary_stl_grid(4, 1.0);
    let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".to_vec();
    let ply = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n1 0 0\n0 1 0\n".to_vec();
    let glb = b"glTF\x02\x00\x00\x00\x0c\x00\x00\x00".to_vec();
    vec![("stl", stl), ("obj", obj), ("ply", ply), ("glb", glb)]
}

fn bench_fast_stl_decode(c: &mut Criterion) {
    let bytes = binary_stl_grid(STL_SIDE, 1.0);
    let mut group = c.benchmark_group("thumbnail");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("fast", "stl_decode_160_grid"), |b| {
        b.iter(|| {
            drop(black_box(try_read_fast_thumbnail_mesh_for_kind(
                FormatKind::Stl,
                black_box(&bytes),
            )));
        });
    });
    group.finish();
}

fn bench_fast_obj_decode(c: &mut Criterion) {
    let bytes = obj_grid(OBJ_SIDE, 1.0);
    let mut group = c.benchmark_group("thumbnail");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("fast", "obj_decode_64_grid"), |b| {
        b.iter(|| {
            drop(black_box(try_read_fast_thumbnail_mesh_for_kind(
                FormatKind::Obj,
                black_box(&bytes),
            )));
        });
    });
    group.finish();
}

fn bench_format_inference(c: &mut Criterion) {
    let samples = format_samples();
    let mut group = c.benchmark_group("thumbnail");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("format", "inference_samples"), |b| {
        b.iter(|| {
            let mut recognized = 0_usize;
            for _ in 0..64 {
                for (extension, bytes) in black_box(&samples) {
                    if infer_thumbnail_format(Some(*extension), black_box(bytes)).is_ok() {
                        recognized += 1;
                    }
                }
            }
            black_box(recognized)
        });
    });
    group.finish();
}

fn bench_placeholder(c: &mut Criterion) {
    let spec = ThumbnailSpec {
        size_px: PLACEHOLDER_SIZE_PX,
        ..ThumbnailSpec::default()
    };
    let mut group = c.benchmark_group("thumbnail");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("placeholder", "corrupt_128"), |b| {
        b.iter(|| {
            drop(black_box(placeholder_thumbnail_kind(
                black_box(spec),
                PlaceholderKind::Corrupt,
            )));
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_fast_stl_decode,
    bench_fast_obj_decode,
    bench_format_inference,
    bench_placeholder
);
criterion_main!(benches);
