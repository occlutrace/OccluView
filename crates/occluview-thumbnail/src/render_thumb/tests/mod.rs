//! Shared thumbnail test fixtures and helpers.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use occluview_formats::FormatError;
use occluview_render::{AdapterPolicy, ThumbnailSpec};

use crate::placeholder::{placeholder_thumbnail, placeholder_thumbnail_kind};

use super::cache::thumbnail_stream_cache;
use super::concurrency::test_support::render_coalesced_thumbnail;
use super::concurrency::{ThumbnailJobOutcome, run_thumbnail_job_with_permit};
use super::file::FileThumbnailCacheKeys;
use super::loading::{load_thumbnail_mesh_from_bytes_kind, load_thumbnail_mesh_from_file};
use super::outcome::{thumbnail_attempt_for_job_result, thumbnail_attempt_for_worker_outcome};
use super::preflight::prepare_stream_thumbnail_render;
use super::stream::{StreamThumbnailJob, render_stream_thumbnail_worker};
use super::test_support::{render_file_thumbnail_job, render_mesh_thumbnail};

use super::*;

mod api;
mod attempts;
mod burst_stress;
mod cache_behavior;
mod downsample;
mod fidelity;
mod fixtures;
mod framing;
mod job_lanes;
mod path_key;
mod placeholder_ladder;
mod robustness;

// Render deadline for the large fixtures; timeout behavior has dedicated tests.
const LARGE_FIXTURE_RENDER_TIMEOUT: Duration = Duration::from_secs(30);

fn render_file_worker_with_private_gate(
    path: &Path,
    spec: ThumbnailSpec,
    timeout: Duration,
) -> ThumbnailAttempt {
    render_file_worker_with_private_gate_and_gate(path, spec, timeout).0
}

fn render_file_worker_with_private_gate_and_gate(
    path: &Path,
    spec: ThumbnailSpec,
    timeout: Duration,
) -> (ThumbnailAttempt, concurrency::ThumbnailJobGate) {
    let gate = concurrency::ThumbnailJobGate::new(1);
    let permit = gate
        .acquire_timeout(Duration::from_secs(5))
        .expect("private gate permit");
    let request = ThumbnailRenderRequest::new(timeout);
    let path = path.to_path_buf();
    let outcome =
        run_thumbnail_job_with_permit(permit, request.response_deadline(), move |progress| {
            file::render_file_thumbnail_worker(path, spec, request, progress);
        });
    (
        thumbnail_attempt_for_worker_outcome(outcome, request, "file"),
        gate,
    )
}

fn spec_256() -> ThumbnailSpec {
    ThumbnailSpec {
        size_px: 256,
        ..Default::default()
    }
}

fn transparent_edge_pixels_2x2() -> Vec<u8> {
    vec![200, 100, 50, 255, 0, 0, 0, 0, 200, 100, 50, 255, 0, 0, 0, 0]
}

fn transparent_edge_pixels_1x1() -> Vec<u8> {
    vec![200, 100, 50, 127]
}

/// Fully transparent, fully opaque, and visible pixel counts of `spec`-sized RGBA8 output.
fn thumbnail_alpha_counts(pixels: &[u8], spec: ThumbnailSpec) -> (usize, usize, usize) {
    let pixel_count = usize::from(spec.size_px) * usize::from(spec.size_px);
    assert_eq!(pixels.len(), pixel_count * 4);

    let chunks = pixels.as_chunks::<4>().0;
    let transparent = chunks.iter().filter(|px| px[3] == 0).count();
    let opaque = chunks.iter().filter(|px| px[3] == 255).count();
    let visible = chunks.iter().filter(|px| px[3] > 0).count();
    (transparent, opaque, visible)
}

fn interior_hole_count(pixels: &[u8], size: usize) -> usize {
    let mut holes = 0usize;
    for y in 0..size {
        let mut left = None;
        let mut right = 0usize;
        for x in 0..size {
            if pixels[(y * size + x) * 4 + 3] > 0 {
                if left.is_none() {
                    left = Some(x);
                }
                right = x;
            }
        }
        if let Some(left) = left {
            for x in left..=right {
                if pixels[(y * size + x) * 4 + 3] == 0 {
                    holes += 1;
                }
            }
        }
    }
    holes
}

fn assert_transparent_background(transparent: usize, pixel_count: usize) {
    assert!(
        transparent > pixel_count / 16,
        "thumbnail should keep transparent background pixels"
    );
}

fn assert_transparent_thumbnail_with_mesh_pixels(pixels: &[u8], spec: ThumbnailSpec) {
    let pixel_count = usize::from(spec.size_px) * usize::from(spec.size_px);
    let (transparent, opaque, _visible) = thumbnail_alpha_counts(pixels, spec);

    assert_transparent_background(transparent, pixel_count);
    assert!(
        opaque > (pixel_count / 64).max(4),
        "thumbnail should contain a visible rendered mesh"
    );
}

fn assert_visible_thumbnail_pixels(pixels: &[u8], spec: ThumbnailSpec) {
    let pixel_count = usize::from(spec.size_px) * usize::from(spec.size_px);
    let (transparent, _opaque, visible) = thumbnail_alpha_counts(pixels, spec);

    assert_transparent_background(transparent, pixel_count);
    assert!(
        visible > (pixel_count / 64).max(4),
        "thumbnail should contain a visible rendered mesh"
    );
}
