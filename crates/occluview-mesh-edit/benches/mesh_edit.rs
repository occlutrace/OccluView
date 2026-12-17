//! Mesh edit benchmarks: hole filling, repair, bridge split and plane section.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "fixed benchmark fixtures cast bounded grid coordinates and angles"
)]

use std::hint::black_box;
use std::time::Duration;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use glam::Vec3;
use occluview_mesh_edit::{
    BridgeSplitRequest, EditVertex, MeshEditBuffers, MeshEditOptions, MeshTopology, RepairOptions,
    SectionPlane, fill_holes, plane_section, repair_mesh, split_bridge,
};

const GRID_SIDE: usize = 96;
const GRID_SPACING_MM: f32 = 1.0;
const HOLE_START: usize = 44;
const HOLE_CELLS: usize = 4;
const TORUS_MAJOR: usize = 48;
const TORUS_MINOR: usize = 24;
const SPHERE_LAT: usize = 80;
const SPHERE_LON: usize = 120;

fn grid_with_hole() -> MeshEditBuffers {
    let mut vertices = Vec::with_capacity(GRID_SIDE * GRID_SIDE);
    for row in 0..GRID_SIDE {
        let y = row as f32 * GRID_SPACING_MM;
        for column in 0..GRID_SIDE {
            let x = column as f32 * GRID_SPACING_MM;
            vertices.push(EditVertex::at([x, y, 0.0]));
        }
    }
    let index = |column: usize, row: usize| -> u32 {
        u32::try_from(row * GRID_SIDE + column).unwrap_or(u32::MAX)
    };
    let mut indices = Vec::with_capacity((GRID_SIDE - 1) * (GRID_SIDE - 1) * 6);
    for row in 0..GRID_SIDE - 1 {
        for column in 0..GRID_SIDE - 1 {
            let hole_columns = HOLE_START..HOLE_START + HOLE_CELLS;
            let inside_hole = hole_columns.contains(&column) && hole_columns.contains(&row);
            if inside_hole {
                continue;
            }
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
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn closed_torus() -> MeshEditBuffers {
    let mut vertices = Vec::with_capacity(TORUS_MAJOR * TORUS_MINOR);
    let major_radius = 3.0_f32;
    let minor_radius = 1.0_f32;
    for major in 0..TORUS_MAJOR {
        let u = std::f32::consts::TAU * major as f32 / TORUS_MAJOR as f32;
        for minor in 0..TORUS_MINOR {
            let v = std::f32::consts::TAU * minor as f32 / TORUS_MINOR as f32;
            let radial = major_radius + minor_radius * v.cos();
            vertices.push(EditVertex::at([
                radial * u.cos(),
                radial * u.sin(),
                minor_radius * v.sin(),
            ]));
        }
    }
    let vertex = |major: usize, minor: usize| -> u32 {
        u32::try_from((major % TORUS_MAJOR) * TORUS_MINOR + (minor % TORUS_MINOR))
            .unwrap_or(u32::MAX)
    };
    let mut indices = Vec::with_capacity(TORUS_MAJOR * TORUS_MINOR * 6);
    for major in 0..TORUS_MAJOR {
        for minor in 0..TORUS_MINOR {
            let a = vertex(major, minor);
            let b = vertex(major + 1, minor);
            let c = vertex(major + 1, minor + 1);
            let d = vertex(major, minor + 1);
            indices.extend([a, b, c, a, c, d]);
        }
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn uv_sphere() -> (Vec<[f32; 3]>, Vec<u32>) {
    let radius = 10.0_f64;
    let mut positions = Vec::with_capacity((SPHERE_LAT + 1) * SPHERE_LON);
    for lat_step in 0..=SPHERE_LAT {
        let lat = std::f64::consts::PI * (lat_step as f64 / SPHERE_LAT as f64);
        for lon_step in 0..SPHERE_LON {
            let lon = 2.0 * std::f64::consts::PI * (lon_step as f64 / SPHERE_LON as f64);
            positions.push([
                (radius * lat.sin() * lon.cos()) as f32,
                (radius * lat.sin() * lon.sin()) as f32,
                (radius * lat.cos()) as f32,
            ]);
        }
    }
    let mut indices = Vec::with_capacity(SPHERE_LAT * SPHERE_LON * 6);
    for lat_step in 0..SPHERE_LAT {
        for lon_step in 0..SPHERE_LON {
            let next_lon = (lon_step + 1) % SPHERE_LON;
            let p00 = u32::try_from(lat_step * SPHERE_LON + lon_step).unwrap_or(u32::MAX);
            let p01 = u32::try_from(lat_step * SPHERE_LON + next_lon).unwrap_or(u32::MAX);
            let p10 = u32::try_from((lat_step + 1) * SPHERE_LON + lon_step).unwrap_or(u32::MAX);
            let p11 = u32::try_from((lat_step + 1) * SPHERE_LON + next_lon).unwrap_or(u32::MAX);
            indices.extend_from_slice(&[p00, p10, p11, p00, p11, p01]);
        }
    }
    (positions, indices)
}

fn bench_fill_holes(c: &mut Criterion) {
    let mesh = grid_with_hole();
    let mut group = c.benchmark_group("mesh_edit");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("fill_holes", "grid_96"), |b| {
        b.iter(|| {
            drop(black_box(fill_holes(
                black_box(&mesh),
                None,
                MeshEditOptions::default(),
            )));
        });
    });
    group.finish();
}

fn bench_repair_mesh(c: &mut Criterion) {
    let mesh = grid_with_hole();
    let mut group = c.benchmark_group("mesh_edit");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("repair", "grid_96_hole"), |b| {
        b.iter(|| {
            drop(black_box(repair_mesh(
                black_box(&mesh),
                RepairOptions::default(),
            )));
        });
    });
    group.finish();
}

fn bench_bridge_split(c: &mut Criterion) {
    let mesh = closed_torus();
    let request = BridgeSplitRequest {
        center: Vec3::ZERO,
        normal: Vec3::X,
        kerf_mm: 0.05,
        disc_radius_mm: 60.0,
        max_disc_radius_mm: 60.0,
    };
    let mut group = c.benchmark_group("mesh_edit");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("bridge_split", "torus_48x24"), |b| {
        b.iter(|| {
            drop(black_box(split_bridge(
                black_box(&mesh),
                black_box(request),
            )));
        });
    });
    group.finish();
}

fn bench_plane_section(c: &mut Criterion) {
    let (positions, indices) = uv_sphere();
    let Ok(plane) = SectionPlane::new(Vec3::new(0.5_f32, 0.5, 0.707).normalize(), 3.0) else {
        return;
    };
    let mut group = c.benchmark_group("mesh_edit");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("plane_section", "sphere_80x120"), |b| {
        b.iter(|| {
            drop(black_box(plane_section(
                black_box(&positions),
                black_box(&indices),
                plane,
            )));
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_fill_holes,
    bench_repair_mesh,
    bench_bridge_split,
    bench_plane_section
);
criterion_main!(benches);
