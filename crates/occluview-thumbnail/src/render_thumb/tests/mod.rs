use super::*;
use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use occluview_formats::FormatError;
use occluview_render::AdapterPolicy;

use crate::placeholder::{placeholder_thumbnail, placeholder_thumbnail_kind};

use super::concurrency::{ThumbnailJobGate, render_coalesced_thumbnail};
use super::file::{
    FileThumbnailCacheKeys, file_thumbnail_can_share_primary_bytes, render_file_thumbnail_job,
};
use super::loading::{
    load_thumbnail_mesh_from_bytes_kind, load_thumbnail_mesh_from_file,
    load_thumbnail_mesh_from_opened_file, thumbnail_format_kind_from_file_bytes,
};
use super::outcome::{thumbnail_attempt_for_job_result, thumbnail_attempt_for_worker_outcome};
use super::preflight::{
    FileThumbnailPreflightError, StreamThumbnailPreflightError, prepare_file_thumbnail_render,
    prepare_stream_thumbnail_render,
};
use super::stream::render_stream_thumbnail_worker;
use support::wait_for_thumbnail_file_cache;

mod api;
mod attempts;
mod burst_stress;
mod cache_behavior;
mod fixtures;
mod fidelity;
mod framing;
mod job_lanes;
mod pixels;
mod placeholder_ladder;
mod robustness;
pub(super) mod support;

// Render deadline for the large fixtures; timeout behavior has dedicated tests.
const LARGE_FIXTURE_RENDER_TIMEOUT: Duration = Duration::from_secs(30);

fn spec_256() -> ThumbnailSpec {
    ThumbnailSpec {
        size_px: 256,
        ..Default::default()
    }
}

fn assert_tint_eq(actual: [f32; 4], expected: [f32; 4]) {
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(left, right)| left.to_bits() == right.to_bits()),
        "actual={actual:?} expected={expected:?}"
    );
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

/// Count transparent pixels enclosed by each row's lit span.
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
