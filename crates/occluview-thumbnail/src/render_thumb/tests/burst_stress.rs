//! Concurrent request bursts over the shared job gate and thumbnail caches.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use occluview_render::ThumbnailSpec;

use crate::placeholder::{PlaceholderKind, placeholder_thumbnail, placeholder_thumbnail_kind};

use super::fixtures::write_mixed_folder_fixture;
use super::*;

#[test]
fn concurrent_mixed_requests_each_yield_a_bitmap_never_nothing() {
    let spec = ThumbnailSpec {
        size_px: 96,
        ..Default::default()
    };
    let expected_len = usize::from(spec.size_px) * usize::from(spec.size_px) * 4;
    let timeout = LARGE_FIXTURE_RENDER_TIMEOUT;

    let mut corrupt_stl = fixtures::binary_stl_cube();
    corrupt_stl.truncate(120);

    let files: Vec<(&str, Vec<u8>)> = vec![
        (
            "surface-a.ply",
            fixtures::large_binary_ply_surface_grid(6 * 1024 * 1024),
        ),
        (
            "surface-b.ply",
            fixtures::large_binary_ply_surface_grid(5 * 1024 * 1024),
        ),
        (
            "cloud.ply",
            fixtures::large_binary_ply_point_grid(8 * 1024 * 1024),
        ),
        (
            "surface.stl",
            fixtures::large_binary_stl_tessellated_plane(12 * 1024 * 1024),
        ),
        (
            "surface.obj",
            fixtures::large_colored_obj_tiles(6 * 1024 * 1024),
        ),
        ("small.stl", fixtures::binary_stl_cube()),
        ("colored.ply", fixtures::colored_ply_cube().to_vec()),
        ("corrupt.stl", corrupt_stl),
        ("notes.txt", b"this is not a mesh at all".to_vec()),
    ];

    let paths: Vec<PathBuf> = files
        .into_iter()
        .map(|(name, bytes)| write_mixed_folder_fixture(name, &bytes))
        .collect();

    let handles: Vec<_> = paths
        .iter()
        .cloned()
        .map(|path| {
            thread::spawn(move || {
                let pixels =
                    render_thumbnail_file_or_placeholder_with_timeout(&path, spec, timeout);
                (path, pixels)
            })
        })
        .collect();

    for handle in handles {
        let (path, pixels) = handle
            .join()
            .expect("no thumbnail request thread may panic across the concurrent burst");
        assert_eq!(
            pixels.len(),
            expected_len,
            "{} came back without a full-size bitmap (len {})",
            path.display(),
            pixels.len()
        );
        assert!(
            pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
            "{} produced an entirely empty bitmap (no visible pixels)",
            path.display()
        );
        drop(fs::remove_file(path));
    }
}

#[test]
fn twenty_four_thread_mixed_burst_serves_the_queue_instead_of_dropping_it() {
    let spec = ThumbnailSpec {
        size_px: 96,
        ..Default::default()
    };

    let mut templates: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 0..5 {
        templates.push((
            format!("surface-{index}.stl"),
            fixtures::large_binary_stl_tessellated_plane((5 + index) * 1024 * 1024),
        ));
    }
    for index in 0..4 {
        templates.push((
            format!("surface-{index}.obj"),
            fixtures::large_colored_obj_tiles((4 + index) * 1024 * 1024),
        ));
    }
    for index in 0..4 {
        templates.push((
            format!("cloud-{index}.ply"),
            fixtures::large_binary_ply_point_grid((5 + index) * 1024 * 1024),
        ));
    }
    for index in 0..4 {
        templates.push((format!("small-{index}.stl"), fixtures::binary_stl_cube()));
    }
    let mut corrupt = fixtures::binary_stl_cube();
    corrupt.truncate(120);
    for index in 0..4 {
        templates.push((format!("corrupt-{index}.stl"), corrupt.clone()));
    }
    for index in 0..3 {
        templates.push((
            format!("colored-{index}.ply"),
            fixtures::colored_ply_cube().to_vec(),
        ));
    }

    let paths: Vec<PathBuf> = templates
        .iter()
        .map(|(name, bytes)| write_mixed_folder_fixture(name, bytes))
        .collect();

    let handles: Vec<_> = paths
        .iter()
        .cloned()
        .map(|path| {
            thread::spawn(move || {
                let attempt = try_render_thumbnail_file(&path, spec, LARGE_FIXTURE_RENDER_TIMEOUT);
                (path, attempt)
            })
        })
        .collect();

    let mut completed = 0_usize;
    for handle in handles {
        let (path, attempt) = handle.join().expect("no burst request thread may panic");
        if matches!(attempt, ThumbnailAttempt::Bitmap(_)) {
            completed += 1;
        }
        drop(fs::remove_file(path));
    }
    assert!(
        completed > 0,
        "no request in a 24-file burst produced a render, so the queue dropped the work"
    );
}

#[test]
fn deadline_under_contention_yields_placeholders_never_errors_or_missing_bitmaps() {
    let spec = ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    };
    let expected_len = usize::from(spec.size_px) * usize::from(spec.size_px) * 4;

    let paths: Vec<PathBuf> = (0..24)
        .map(|index| {
            let bytes = fixtures::large_binary_stl_tessellated_plane((4 + index % 6) * 1024 * 1024);
            write_mixed_folder_fixture(&format!("contended-{index}.stl"), &bytes)
        })
        .collect();

    let handles: Vec<_> = paths
        .iter()
        .cloned()
        .map(|path| {
            thread::spawn(move || {
                let pixels = render_thumbnail_file_or_placeholder_with_timeout(
                    &path,
                    spec,
                    Duration::from_millis(20),
                );
                (path, pixels)
            })
        })
        .collect();

    for handle in handles {
        let (path, pixels) = handle.join().expect("no contended request may panic");
        assert_eq!(
            pixels.len(),
            expected_len,
            "{} returned a wrong-size buffer under a short deadline",
            path.display()
        );
        assert!(
            pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
            "{} returned an empty bitmap under a short deadline",
            path.display()
        );
        drop(fs::remove_file(path));
    }
}

#[test]
fn render_that_outran_the_callers_deadline_still_populates_the_cache() {
    let spec = ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    };
    let mut bytes = fixtures::large_binary_stl_tessellated_plane(4 * 1024 * 1024);
    fixtures::tag_stl_header(&mut bytes, b"progr001");
    let path = write_mixed_folder_fixture("progressive.stl", &bytes);
    let metadata = cache::test_support::thumbnail_file_metadata(&path).expect("fixture metadata");
    let key = cache::test_support::thumbnail_file_cache_key(&path, &metadata);

    let (_early, gate) =
        render_file_worker_with_private_gate_and_gate(&path, spec, Duration::from_millis(20));
    let permit = gate
        .acquire_timeout(Duration::from_secs(30))
        .expect("the timed-out background render must release its lane");
    drop(permit);
    assert!(
        thumbnail_file_cache()
            .lock()
            .ok()
            .and_then(|mut cache| cache.get(&key, spec.size_px))
            .is_some(),
        "a timed-out render must still populate the cache for the repaint"
    );
    let cached = thumbnail_file_cache()
        .lock()
        .ok()
        .and_then(|mut cache| cache.get(&key, spec.size_px))
        .expect("the cached render must remain available for the repaint");
    assert_eq!(
        cached.len(),
        usize::from(spec.size_px) * usize::from(spec.size_px) * 4
    );
    assert_ne!(
        cached,
        placeholder_thumbnail(spec),
        "the cache must hold the real render, not a placeholder"
    );
    drop(fs::remove_file(path));
}

#[test]
fn mixed_format_burst_resolves_every_verdict_concurrently() {
    let spec = ThumbnailSpec {
        size_px: 48,
        ..Default::default()
    };
    let stl_path = fixtures::write_temp_fixture("burst-real.stl", &fixtures::binary_stl_cube());
    let obj_path =
        fixtures::write_temp_fixture("burst-real.obj", fixtures::colored_obj_cube().as_bytes());
    let corrupt_path = {
        let mut bytes = vec![0u8; 84];
        bytes[80..84].copy_from_slice(&5000u32.to_le_bytes());
        fixtures::write_temp_fixture("burst-corrupt.stl", &bytes)
    };

    let mut requests = Vec::new();
    for _round in 0..2 {
        requests.extend(burst_round(spec, &stl_path, &obj_path, &corrupt_path));
    }

    let handles: Vec<_> = requests
        .into_iter()
        .map(|(label, request, expect)| (label, thread::spawn(request), expect))
        .collect();
    for (label, handle, expect) in handles {
        let attempt = handle.join().expect("burst request panicked");
        assert_burst_verdict(spec, label, attempt, &expect);
    }

    for path in [stl_path, obj_path, corrupt_path] {
        drop(fs::remove_file(path));
    }
}

#[test]
fn mixed_folder_burst_renders_supported_file_thumbnails_despite_noise() {
    let spec = ThumbnailSpec {
        size_px: 96,
        ..Default::default()
    };
    let timeout = LARGE_FIXTURE_RENDER_TIMEOUT;
    let mut paths = Vec::new();

    for index in 0..24 {
        paths.push(write_mixed_folder_fixture(
            &format!("noise-{index}.txt"),
            b"not a mesh",
        ));
    }
    paths.push(write_mixed_folder_fixture(
        "scan-a.obj",
        fixtures::colored_obj_cube().as_bytes(),
    ));
    paths.push(write_mixed_folder_fixture(
        "scan-b.stl",
        &fixtures::binary_stl_cube(),
    ));
    paths.push(write_mixed_folder_fixture(
        "scan-c.ply",
        fixtures::colored_ply_cube(),
    ));

    let handles = paths
        .iter()
        .cloned()
        .map(|path| {
            thread::spawn(move || {
                let pixels =
                    render_thumbnail_file_or_placeholder_with_timeout(&path, spec, timeout);
                (path, pixels)
            })
        })
        .collect::<Vec<_>>();

    let mut supported_count = 0;
    for handle in handles {
        let (path, pixels) = handle
            .join()
            .expect("thumbnail worker thread should not panic");
        let extension = path.extension().and_then(|extension| extension.to_str());
        if matches!(extension, Some("obj" | "stl" | "ply")) {
            supported_count += 1;
            assert_ne!(
                pixels,
                placeholder_thumbnail(spec),
                "supported thumbnail fell back to placeholder in mixed folder burst: {}",
                path.display()
            );
            assert_transparent_thumbnail_with_mesh_pixels(&pixels, spec);
        } else {
            assert_eq!(pixels, placeholder_thumbnail(spec));
        }
        drop(fs::remove_file(path));
    }
    assert_eq!(supported_count, 3);
}

type BurstRequest = (
    &'static str,
    Box<dyn FnOnce() -> ThumbnailAttempt + Send>,
    BurstExpectation,
);

enum BurstExpectation {
    RealBitmap,
    ExactPlaceholder(Vec<u8>),
}

fn burst_round(
    spec: ThumbnailSpec,
    stl_path: &Path,
    obj_path: &Path,
    corrupt_path: &Path,
) -> Vec<BurstRequest> {
    let budget = Duration::from_secs(30);
    let stl = stl_path.to_path_buf();
    let obj = obj_path.to_path_buf();
    let corrupt = corrupt_path.to_path_buf();
    let ply_stream = Arc::<[u8]>::from(fixtures::colored_ply_cube());
    let stl_stream = Arc::<[u8]>::from(fixtures::binary_stl_cube());
    let noise_stream = Arc::<[u8]>::from(&b"\x07\x03garbage that matches no reader"[..]);

    vec![
        (
            "stl file",
            Box::new(move || try_render_thumbnail_file(&stl, spec, budget)),
            BurstExpectation::RealBitmap,
        ),
        (
            "obj file",
            Box::new(move || try_render_thumbnail_file(&obj, spec, budget)),
            BurstExpectation::RealBitmap,
        ),
        (
            "ply stream",
            Box::new(move || {
                try_render_thumbnail_shared(Some("ply".to_string()), ply_stream, spec, budget)
            }),
            BurstExpectation::RealBitmap,
        ),
        (
            "extensionless stl stream",
            Box::new(move || try_render_thumbnail_shared(None, stl_stream, spec, budget)),
            BurstExpectation::RealBitmap,
        ),
        (
            "corrupt stl file",
            Box::new(move || try_render_thumbnail_file(&corrupt, spec, budget)),
            BurstExpectation::ExactPlaceholder(placeholder_thumbnail_kind(
                spec,
                PlaceholderKind::Corrupt,
            )),
        ),
        (
            "unrecognized stream",
            Box::new(move || try_render_thumbnail_shared(None, noise_stream, spec, budget)),
            BurstExpectation::ExactPlaceholder(placeholder_thumbnail(spec)),
        ),
    ]
}

fn assert_burst_verdict(
    spec: ThumbnailSpec,
    label: &str,
    attempt: ThumbnailAttempt,
    expect: &BurstExpectation,
) {
    assert_ne!(
        attempt,
        ThumbnailAttempt::TransientFailure,
        "{label} reported a transient failure inside a generous budget"
    );
    let ThumbnailAttempt::Bitmap(pixels) = attempt else {
        return;
    };
    match expect {
        BurstExpectation::RealBitmap => {
            assert_ne!(
                pixels,
                placeholder_thumbnail(spec),
                "{label} must render real geometry, not the plain placeholder"
            );
            assert_ne!(
                pixels,
                placeholder_thumbnail_kind(spec, PlaceholderKind::Corrupt),
                "{label} must render real geometry, not the corrupt placeholder"
            );
            assert!(
                pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                "{label} rendered a fully transparent tile"
            );
        }
        BurstExpectation::ExactPlaceholder(expected) => {
            assert_eq!(&pixels, expected, "{label} verdict drifted");
        }
    }
}
