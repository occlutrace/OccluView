//! CPU-side render preparation benchmarks: uniforms, scene sources and packing.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "fixed benchmark fixtures convert bounded grid and vertex indices"
)]

use std::hint::black_box;
use std::sync::Arc;
use std::time::Duration;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use glam::Vec3;
use occluview_contact::{CLINICAL, ContactScale};
use occluview_core::{Aabb, Camera, Mesh, MeshBuilder, Vertex};
use occluview_render::{
    ClipPlane, ContactFieldTexels, ContactPaintSource, GpuCamera, GpuMeshUniform,
    PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate, camera_ortho_proj_matrix,
    camera_view_matrix, cut_view_camera, cut_view_camera_focused,
};

const SCENE_SIDE: usize = 96;
const FIELD_MAX_WIDTH: u32 = 128;
const LAYER_COUNT: usize = 32;

fn scene_mesh() -> Option<Mesh> {
    let mut builder = MeshBuilder::new().with_name("render-bench").reserve(
        SCENE_SIDE * SCENE_SIDE,
        (SCENE_SIDE - 1) * (SCENE_SIDE - 1) * 6,
    );
    for row in 0..SCENE_SIDE {
        let y = row as f32;
        for column in 0..SCENE_SIDE {
            let x = column as f32;
            let z = 0.25 * (x * 0.07).sin() * (y * 0.05).cos();
            builder.push_vertex(Vertex::at(Vec3::new(x, y, z)));
        }
    }
    let stride = u32::try_from(SCENE_SIDE).unwrap_or(u32::MAX);
    for row in 0..SCENE_SIDE - 1 {
        for column in 0..SCENE_SIDE - 1 {
            let a = u32::try_from(row).unwrap_or(u32::MAX) * stride
                + u32::try_from(column).unwrap_or(u32::MAX);
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            builder.push_triangle(a, b, d);
            builder.push_triangle(a, d, c);
        }
    }
    builder.build().ok()
}

fn field_values(vertex_count: usize) -> Vec<f32> {
    (0..vertex_count)
        .map(|index| {
            if index % 1021 == 0 {
                f32::INFINITY
            } else {
                let fraction = (index % 257) as f32 / 257.0;
                fraction * 0.45 - 0.35
            }
        })
        .collect()
}

fn contact_field(vertex_count: usize) -> Option<ContactFieldTexels> {
    ContactFieldTexels::from_values(&field_values(vertex_count), FIELD_MAX_WIDTH)
}

fn bench_mesh_uniform_pack(c: &mut Criterion) {
    let table = ContactScale::new(&CLINICAL, CLINICAL.load_mm).stop_table();
    let count = usize::try_from(table.count)
        .unwrap_or(table.stops.len())
        .min(table.stops.len());
    let stops = &table.stops[..count];
    let far = table.ramp[2];
    let fade = table.ramp[3];
    let mut group = c.benchmark_group("render");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(
        BenchmarkId::new("uniforms", "mesh_contact_pack_64_layers"),
        |b| {
            b.iter(|| {
                let mut stored = 0_usize;
                let mut checksum = 0.0_f32;
                for _ in 0..64 {
                    let mut uniform = GpuMeshUniform::identity();
                    uniform.opacity = 0.85;
                    stored += uniform.set_contact_paint(128, far, fade, black_box(stops));
                    checksum += uniform.contact_field_width + uniform.contact_gap[0];
                    checksum += uniform.contact_stop_count as f32;
                    black_box(&uniform);
                }
                black_box((stored, checksum))
            });
        },
    );
    group.finish();
}

fn bench_prepared_scene_sources(c: &mut Criterion) {
    let Some(mesh) = scene_mesh() else {
        return;
    };
    let Some(field) = contact_field(mesh.vertices().len()) else {
        return;
    };
    let field = Arc::new(field);
    let table = ContactScale::new(&CLINICAL, CLINICAL.load_mm).stop_table();
    let count = usize::try_from(table.count)
        .unwrap_or(table.stops.len())
        .min(table.stops.len());
    let stops = &table.stops[..count];
    let far = table.ramp[2];
    let fade = table.ramp[3];
    let mut group = c.benchmark_group("render");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(
        BenchmarkId::new("scene", "prepared_sources_32_layers"),
        |b| {
            b.iter(|| {
                let mut sources = Vec::with_capacity(LAYER_COUNT);
                for layer in 0..LAYER_COUNT {
                    let mut uniform = GpuMeshUniform::identity();
                    uniform.set_contact_paint(128, far, fade, stops);
                    sources.push(PreparedSceneSource {
                        mesh: black_box(&mesh),
                        uniform,
                        visible: true,
                        wireframe: false,
                        contact: Some(ContactPaintSource::new(
                            Arc::clone(&field),
                            u64::try_from(layer).unwrap_or(u64::MAX),
                        )),
                    });
                }
                drop(black_box(sources));
            });
        },
    );
    group.finish();
}

fn bench_prepared_scene_updates(c: &mut Criterion) {
    let Some(mesh) = scene_mesh() else {
        return;
    };
    let Some(field) = contact_field(mesh.vertices().len()) else {
        return;
    };
    let field = Arc::new(field);
    let table = ContactScale::new(&CLINICAL, CLINICAL.load_mm).stop_table();
    let count = usize::try_from(table.count)
        .unwrap_or(table.stops.len())
        .min(table.stops.len());
    let stops = &table.stops[..count];
    let far = table.ramp[2];
    let fade = table.ramp[3];
    let mut group = c.benchmark_group("render");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("scene", "updates_pack_32_layers"), |b| {
        b.iter(|| {
            let topology = PreparedSceneTopology::from_mesh(black_box(&mesh));
            let mut updates = Vec::with_capacity(LAYER_COUNT);
            for layer in 0..LAYER_COUNT {
                let mut uniform = GpuMeshUniform::identity();
                uniform.opacity = 0.85;
                uniform.set_contact_paint(128, far, fade, stops);
                updates.push(PreparedSceneUpdate {
                    topology,
                    uniform,
                    visible: layer % 2 == 0,
                    wireframe: false,
                    contact: Some(ContactPaintSource::new(
                        Arc::clone(&field),
                        u64::try_from(layer).unwrap_or(u64::MAX),
                    )),
                });
            }
            drop(black_box((topology, updates)));
        });
    });
    group.finish();
}

fn bench_camera_uniform_pack(c: &mut Criterion) {
    let camera = Camera {
        target: Vec3::new(0.0, 0.0, 0.5),
        orbit_pivot: Vec3::ZERO,
        distance: 60.0,
        yaw: 0.4,
        pitch: 0.25,
        orthographic_height: 24.0,
        near: -500.0,
        far: 1000.0,
        ..Camera::default()
    };
    let bbox = Aabb::from_min_max(Vec3::new(-8.0, -6.0, -4.0), Vec3::new(8.0, 6.0, 4.0));
    let mut group = c.benchmark_group("render");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(BenchmarkId::new("uniforms", "camera_and_cut_pack"), |b| {
        b.iter(|| {
            let view = camera_view_matrix(black_box(&camera));
            let projection = camera_ortho_proj_matrix(black_box(&camera), 16.0 / 9.0);
            let uniform = GpuCamera::new(view, projection, Vec3::new(0.4, 0.8, 0.5), camera.eye());
            let plane = ClipPlane::new(black_box([1.0, 0.0, 0.0]), 2.5);
            let cut = cut_view_camera(black_box(&plane), black_box(bbox));
            let focused = cut_view_camera_focused(black_box(&plane), Vec3::ZERO, 8.0, 16.0);
            let digest = uniform.camera_pos[0] + cut.camera_pos[1] + focused.projection[4];
            black_box(digest)
        });
    });
    group.finish();
}

fn bench_contact_field_pack(c: &mut Criterion) {
    let values = field_values(SCENE_SIDE * SCENE_SIDE);
    let mut group = c.benchmark_group("render");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(5));
    group.bench_function(
        BenchmarkId::new("uniforms", "contact_field_texels_pack_9k"),
        |b| {
            b.iter(|| {
                drop(black_box(ContactFieldTexels::from_values(
                    black_box(&values),
                    FIELD_MAX_WIDTH,
                )));
            });
        },
    );
    group.finish();
}

criterion_group!(
    benches,
    bench_mesh_uniform_pack,
    bench_prepared_scene_sources,
    bench_prepared_scene_updates,
    bench_camera_uniform_pack,
    bench_contact_field_pack
);
criterion_main!(benches);
