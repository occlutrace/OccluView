use super::*;
use std::fmt::Write as _;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

mod api;
mod attempts;
mod burst_stress;
mod cache_and_jobs;
mod fixtures;
mod framing;
mod placeholder_ladder;
mod robustness;

// Large fixtures pin rendered output; caller timeouts are tested at the shell boundary.
const LARGE_FIXTURE_RENDER_TIMEOUT: Duration = Duration::from_secs(30);

fn assert_tint_eq(actual: [f32; 4], expected: [f32; 4]) {
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(left, right)| left.to_bits() == right.to_bits()),
        "actual={actual:?} expected={expected:?}"
    );
}

/// Count fully transparent pixels between the leftmost and rightmost covered
/// pixel of each row. For a convex silhouette every such pixel is a see-through
/// hole (the speckle artifact); a solid surface scores 0.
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

fn assert_transparent_thumbnail_with_mesh_pixels(pixels: &[u8], spec: ThumbnailSpec) {
    let pixel_count = usize::from(spec.size_px) * usize::from(spec.size_px);
    let expected_len = pixel_count * 4;
    assert_eq!(pixels.len(), expected_len);

    let transparent = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] == 0)
        .count();
    let opaque = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] == 255)
        .count();

    assert!(
        transparent > pixel_count / 16,
        "thumbnail should keep transparent background pixels"
    );
    assert!(
        opaque > (pixel_count / 64).max(4),
        "thumbnail should contain a visible rendered mesh"
    );
}

/// Like [`assert_transparent_thumbnail_with_mesh_pixels`], but accepts partial
/// edge alpha: sparse geometry may have no fully opaque pixel once supersampling
/// applies (see `MAX_SUPERSAMPLED_THUMBNAIL_SIZE_PX` in `rendering.rs`).
fn assert_visible_thumbnail_pixels(pixels: &[u8], spec: ThumbnailSpec) {
    let pixel_count = usize::from(spec.size_px) * usize::from(spec.size_px);
    let expected_len = pixel_count * 4;
    assert_eq!(pixels.len(), expected_len);

    let transparent = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] == 0)
        .count();
    let visible = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count();

    assert!(
        transparent > pixel_count / 16,
        "thumbnail should keep transparent background pixels"
    );
    assert!(
        visible > (pixel_count / 64).max(4),
        "thumbnail should contain a visible rendered mesh"
    );
}
