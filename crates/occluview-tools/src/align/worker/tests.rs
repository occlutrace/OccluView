//! Tests for the background align worker.
#![expect(
    clippy::cast_precision_loss,
    reason = "Fixture grid indices stay far below 2^24."
)]

use std::sync::Arc;

use eframe::egui;

use occluview_align::{
    CancelFlag, Confidence, DeviationSettings, Orientation, RampMode, RampSettings, Rigid, Soup,
    SurfaceIndex, deviation, deviation_colors, deviation_stats, ramp_color, suggested_scale_mm,
};
use occluview_geometry::surface::GeometryStop;

use crate::align::overlay::{LEGEND_STEPS, legend_value_mm};
use crate::align::settings::AlignSettings;

use super::*;

mod measurement;
mod worker_lifecycle;

fn measure_key_fixture() -> MeasureKey {
    MeasureKey {
        moving: (1, 2),
        fixed: SurfaceKey {
            geometry: 3,
            pose: 4,
            markings: 0,
        },
        mask: 0,
        influence_radius_bits: 5.0_f64.to_bits(),
        orientation: Orientation::Match,
    }
}

/// A 10 x 10 sheet on z = 0 with its normal along +Z.
fn fixed_sheet() -> (Vec<f32>, Vec<u32>) {
    (
        vec![
            0.0, 0.0, 0.0, //
            10.0, 0.0, 0.0, //
            10.0, 10.0, 0.0, //
            0.0, 10.0, 0.0,
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
}

fn tilted_sheet(offset_mm: f32) -> (Vec<f32>, Vec<u32>) {
    const STEPS: usize = 20;
    let mut positions = Vec::new();
    for row in 0..=STEPS {
        for column in 0..=STEPS {
            let across = column as f32 / STEPS as f32;
            let along = row as f32 / STEPS as f32;
            positions.extend_from_slice(&[across * 10.0, along * 10.0, across * offset_mm]);
        }
    }
    let indices = grid_indices(STEPS);
    (positions, indices)
}

fn grid_indices(steps: usize) -> Vec<u32> {
    let mut indices = Vec::new();
    let width = u32::try_from(steps + 1).unwrap_or(1);
    for row in 0..u32::try_from(steps).unwrap_or(0) {
        for column in 0..u32::try_from(steps).unwrap_or(0) {
            let corner = row * width + column;
            indices.extend_from_slice(&[corner, corner + 1, corner + width]);
            indices.extend_from_slice(&[corner + 1, corner + width + 1, corner + width]);
        }
    }
    indices
}

fn measure_job(generation: u64) -> AlignJob {
    let (fixed_positions, fixed_indices) = fixed_sheet();
    let (moving_positions, moving_indices) = tilted_sheet(0.30);
    measure_job_for(
        generation,
        moving_positions,
        moving_indices,
        fixed_positions,
        fixed_indices,
        measure_key_fixture(),
        AlignSettings::default(),
    )
}

fn identical_scan_measure_job(
    generation: u64,
    positions: Vec<f32>,
    indices: Vec<u32>,
    measure_key: MeasureKey,
) -> AlignJob {
    measure_job_for(
        generation,
        positions.clone(),
        indices.clone(),
        positions,
        indices,
        measure_key,
        AlignSettings {
            influence_radius_mm: 2.0,
            ..AlignSettings::default()
        },
    )
}

fn observable_measure_job(generation: u64) -> AlignJob {
    const STEPS: usize = 20;
    let mut positions = Vec::new();
    for row in 0..=STEPS {
        for column in 0..=STEPS {
            let x = column as f32 / STEPS as f32 * 10.0;
            let y = row as f32 / STEPS as f32 * 10.0;
            let z = 0.35 * (x * 0.8).sin() + 0.25 * (y * 1.1).cos();
            positions.extend_from_slice(&[x, y, z]);
        }
    }
    let indices = grid_indices(STEPS);
    let fixed_key = SurfaceKey {
        geometry: 11,
        pose: 12,
        markings: 0,
    };
    identical_scan_measure_job(
        generation,
        positions,
        indices,
        MeasureKey {
            moving: (13, 14),
            fixed: fixed_key,
            mask: 0,
            influence_radius_bits: 2.0_f64.to_bits(),
            orientation: Orientation::Match,
        },
    )
}

fn line_measure_job(generation: u64) -> AlignJob {
    let mut positions = Vec::new();
    for index in 0..100 {
        let x = index as f32 / 99.0 * 10.0;
        positions.extend_from_slice(&[x, 0.0, 0.0]);
    }
    let (fixed_positions, fixed_indices) = fixed_sheet();
    let fixed_key = SurfaceKey {
        geometry: 21,
        pose: 22,
        markings: 0,
    };
    measure_job_for(
        generation,
        positions,
        Vec::new(),
        fixed_positions,
        fixed_indices,
        MeasureKey {
            moving: (23, 24),
            fixed: fixed_key,
            mask: 0,
            influence_radius_bits: 2.0_f64.to_bits(),
            orientation: Orientation::Match,
        },
        AlignSettings {
            influence_radius_mm: 2.0,
            ..AlignSettings::default()
        },
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "the helper assembles a full measurement job from its explicit inputs"
)]
fn measure_job_for(
    generation: u64,
    moving_positions: Vec<f32>,
    moving_indices: Vec<u32>,
    fixed_world_positions: Vec<f32>,
    fixed_indices: Vec<u32>,
    measure_key: MeasureKey,
    settings: AlignSettings,
) -> AlignJob {
    AlignJob {
        generation,
        request_id: 0,
        kind: AlignJobKind::Measure,
        moving_positions: Arc::new(moving_positions),
        moving_indices: Arc::new(moving_indices),
        fixed_world_positions: Arc::new(fixed_world_positions),
        fixed_indices: Arc::new(fixed_indices),
        measure_key,
        pose: Rigid::default(),
        authored_pose: Affine3A::IDENTITY,
        pairs: Vec::new(),
        mask: None,
        fixed_mask: None,
        settings,
    }
}

fn worker_with_repaint() -> (AlignWorker, std::sync::mpsc::Receiver<()>) {
    let ctx = egui::Context::default();
    let (sender, receiver) = std::sync::mpsc::channel();
    ctx.set_request_repaint_callback(move |_| {
        let _ignored = sender.send(());
    });
    (AlignWorker::spawn_with_repaint(ctx), receiver)
}

/// Wait for the worker's completion repaint, bounded at six seconds.
fn harvest_one(
    worker: &AlignWorker,
    repaint_rx: &std::sync::mpsc::Receiver<()>,
) -> Vec<AlignCompletion> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    loop {
        let batch = worker.drain();
        if !batch.is_empty() {
            return batch;
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() || repaint_rx.recv_timeout(remaining).is_err() {
            return Vec::new();
        }
    }
}

fn wait_until_worker_idle(worker: &AlignWorker) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    while worker.is_busy() {
        assert!(
            std::time::Instant::now() < deadline,
            "the align worker did not become idle"
        );
        thread::sleep(std::time::Duration::from_millis(1));
    }
}

fn cylinder_positions(radius: f32, length: f32, around: usize, along: usize) -> Vec<f32> {
    let mut positions = Vec::new();
    for ring in 0..along {
        let z = ring as f32 / (along - 1) as f32 * length - length * 0.5;
        for step in 0..around {
            let angle = step as f32 / around as f32 * std::f32::consts::TAU;
            positions.extend_from_slice(&[radius * angle.cos(), radius * angle.sin(), z]);
        }
    }
    positions
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Indices are bounded by the fixture grid."
)]
fn cylinder_indices(around: usize, along: usize) -> Vec<u32> {
    let mut indices = Vec::new();
    for ring in 0..along - 1 {
        for step in 0..around {
            let next = (step + 1) % around;
            let a = (ring * around + step) as u32;
            let b = (ring * around + next) as u32;
            let c = ((ring + 1) * around + step) as u32;
            let d = ((ring + 1) * around + next) as u32;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    indices
}
