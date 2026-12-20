//! Contact field, color law, readout and field texture benchmarks.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "fixed benchmark fixtures convert bounded grid counts and coordinates"
)]

use std::hint::black_box;
use std::time::Duration;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use occluview_contact::{
    CLINICAL, ContactLengthUnit, ContactReadoutText, ContactScale, ContactSettings,
    compute_contact_field, format_contact_value_in, pack_field_texels,
};
use occluview_geometry::surface::{CancelFlag, Soup};
use occluview_i18n::NumberFormat;

const PLATE_CELLS: usize = 96;
const ANTAGONIST_CELLS: usize = 100;
const COLOR_SAMPLES: usize = 1024;
const TEXEL_VALUES: usize = 96 * 96;
const READOUT_SAMPLES: [f64; 8] = [0.0, 0.0006, 0.082, 0.9995, 1.25, -0.082, -1.25, f64::NAN];

struct SoupMesh {
    positions: Vec<f32>,
    indices: Vec<u32>,
}

impl SoupMesh {
    fn soup(&self) -> Soup<'_> {
        Soup {
            positions: &self.positions,
            indices: &self.indices,
            mask: None,
        }
    }
}

fn plate(half_x: f64, half_y: f64, cells_x: usize, cells_y: usize, z_mm: f64) -> SoupMesh {
    let mut positions = Vec::with_capacity((cells_x + 1) * (cells_y + 1) * 3);
    for row in 0..=cells_y {
        let y = -half_y + 2.0 * half_y * (row as f64 / cells_y as f64);
        for column in 0..=cells_x {
            let x = -half_x + 2.0 * half_x * (column as f64 / cells_x as f64);
            positions.extend_from_slice(&[x as f32, y as f32, z_mm as f32]);
        }
    }
    let stride = u32::try_from(cells_x + 1).unwrap_or(u32::MAX);
    let mut indices = Vec::with_capacity(cells_x * cells_y * 6);
    for row in 0..cells_y {
        for column in 0..cells_x {
            let corner = u32::try_from(row).unwrap_or(u32::MAX) * stride
                + u32::try_from(column).unwrap_or(u32::MAX);
            let next_row = corner + stride;
            indices.extend_from_slice(&[
                corner,
                corner + 1,
                next_row,
                corner + 1,
                next_row + 1,
                next_row,
            ]);
        }
    }
    SoupMesh { positions, indices }
}

fn contact_plates() -> (SoupMesh, SoupMesh) {
    let subject = plate(10.0, 10.0, PLATE_CELLS, PLATE_CELLS, 0.0);
    let mut antagonist = plate(10.5, 10.5, ANTAGONIST_CELLS, ANTAGONIST_CELLS, 0.0);
    for vertex in antagonist.positions.as_chunks_mut::<3>().0 {
        vertex[2] = -0.08 - 0.012 * vertex[0];
    }
    (subject, antagonist)
}

fn bench_compute_contact_field(c: &mut Criterion) {
    let (subject, antagonist) = contact_plates();
    let settings = ContactSettings::default();
    let cancel = CancelFlag::new();
    let mut group = c.benchmark_group("contact");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("field", "plates_96x96"), |b| {
        b.iter(|| {
            drop(black_box(compute_contact_field(
                black_box(&subject).soup(),
                black_box(&antagonist).soup(),
                black_box(settings),
                &cancel,
            )));
        });
    });
    group.finish();
}

fn bench_contact_color_law(c: &mut Criterion) {
    let samples: Vec<f64> = (0..COLOR_SAMPLES)
        .map(|index| -0.55 + 0.8 * (index as f64 / (COLOR_SAMPLES - 1) as f64))
        .collect();
    let scale = ContactScale::new(&CLINICAL, CLINICAL.load_mm);
    let mut group = c.benchmark_group("contact");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("color_law", "color_at_1k_samples"), |b| {
        b.iter(|| {
            let mut alpha_sum = 0_u32;
            for &value in black_box(&samples) {
                alpha_sum = alpha_sum.wrapping_add(u32::from(scale.color_at(value)[3]));
            }
            black_box(alpha_sum)
        });
    });
    group.finish();
}

fn bench_contact_field_texture_pack(c: &mut Criterion) {
    let values: Vec<f32> = (0..TEXEL_VALUES)
        .map(|index| {
            if index % 997 == 0 {
                f32::INFINITY
            } else {
                (index % 211) as f32 * 0.003 - 0.35
            }
        })
        .collect();
    let mut group = c.benchmark_group("contact");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("field_textures", "pack_9k_values"), |b| {
        b.iter(|| {
            drop(black_box(pack_field_texels(black_box(&values), 128)));
        });
    });
    group.finish();
}

fn bench_contact_readout(c: &mut Criterion) {
    let mut group = c.benchmark_group("contact");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    let text = ContactReadoutText {
        micrometers: "µm".to_owned(),
        millimeters: "mm".to_owned(),
        inches: "in".to_owned(),
        numbers: NumberFormat::for_tag("en"),
    };
    group.bench_function(BenchmarkId::new("readout", "format_samples"), |b| {
        b.iter(|| {
            let mut bytes = 0_usize;
            for &value in black_box(&READOUT_SAMPLES) {
                bytes +=
                    format_contact_value_in(value, ContactLengthUnit::Millimeters, &text).len();
                bytes += format_contact_value_in(value, ContactLengthUnit::Inches, &text).len();
            }
            black_box(bytes)
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_compute_contact_field,
    bench_contact_color_law,
    bench_contact_field_texture_pack,
    bench_contact_readout
);
criterion_main!(benches);
