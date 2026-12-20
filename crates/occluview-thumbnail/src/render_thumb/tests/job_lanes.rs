//! Job gate, worker deadlines, in-flight coalescing, and preflight guards.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use occluview_formats::dispatch::read_opened_file_bytes_with_limit;
use occluview_formats::{FormatError, FormatKind};
use occluview_render::ThumbnailSpec;

use crate::render_thumb::preflight::{
    FileThumbnailPreflightError, StreamThumbnailPreflightError, prepare_file_thumbnail_render,
};

use super::*;

const TEST_WAIT: Duration = Duration::from_secs(5);

#[test]
fn missing_file_errors_do_not_include_case_paths() {
    let path = fixtures::write_temp_fixture("case-identifier.stl", b"");
    fs::remove_file(&path).expect("remove fixture before metadata lookup");
    let error = cache::thumbnail_file_metadata_and_regular(&path).expect_err("missing file");
    for rendered in [format!("{error:?}"), error.to_string()] {
        assert!(!rendered.contains("case-identifier"));
        assert!(!rendered.contains(&path.to_string_lossy().to_string()));
    }
}

#[test]
fn a_job_that_finishes_inside_its_budget_returns_its_value() {
    let gate = concurrency::ThumbnailJobGate::new(1);
    let permit = gate
        .acquire_timeout(Duration::from_secs(1))
        .expect("an idle private gate hands out its permit");
    let outcome = run_thumbnail_job_with_permit(
        permit,
        Instant::now() + Duration::from_secs(5),
        move |progress| {
            drop(progress.send(ThumbnailJobProgress::Prepared));
            drop(progress.send(ThumbnailJobProgress::Finished(7_u8)));
        },
    );
    assert!(matches!(outcome, ThumbnailJobOutcome::Finished(7_u8)));
}

#[test]
fn a_job_that_outruns_its_budget_after_preparing_is_a_render_timeout() {
    let gate = concurrency::ThumbnailJobGate::new(1);
    let permit = gate
        .acquire_timeout(Duration::from_secs(1))
        .expect("an idle private gate hands out its permit");
    let (release_worker, wait_for_release) = std::sync::mpsc::channel::<()>();
    let outcome = run_thumbnail_job_with_permit(
        permit,
        Instant::now() + Duration::from_secs(2),
        move |progress| {
            drop(progress.send(ThumbnailJobProgress::Prepared));
            let _ignored = wait_for_release.recv_timeout(TEST_WAIT);
            drop(progress.send(ThumbnailJobProgress::Finished(7_u8)));
        },
    );
    let _ignored = release_worker.send(());
    assert!(matches!(outcome, ThumbnailJobOutcome::RenderTimedOut));
}

#[test]
fn a_timed_out_worker_keeps_its_lane_until_it_really_finishes() {
    let gate = concurrency::ThumbnailJobGate::new(1);
    let (release_worker, wait_for_release) = std::sync::mpsc::channel::<()>();
    let permit = gate
        .acquire_timeout(Duration::from_secs(1))
        .expect("an idle private gate hands out its permit");
    let first: ThumbnailJobOutcome<u8> = run_thumbnail_job_with_permit(
        permit,
        Instant::now() + Duration::from_secs(1),
        move |progress| {
            drop(progress.send(ThumbnailJobProgress::Prepared));
            let _ignored = wait_for_release.recv_timeout(Duration::from_secs(2));
            drop(progress.send(ThumbnailJobProgress::Finished(7_u8)));
        },
    );
    assert!(
        matches!(first, ThumbnailJobOutcome::RenderTimedOut),
        "a prepared worker is held past the render deadline"
    );
    assert!(
        gate.acquire_timeout(Duration::from_millis(30)).is_none(),
        "the lane is still the timed-out worker's"
    );

    let _ignored = release_worker.send(());
    let mut regained = None;
    for _ in 0..100 {
        if let Some(permit) = gate.acquire_timeout(Duration::from_millis(30)) {
            regained = Some(permit);
            break;
        }
    }
    assert!(
        regained.is_some(),
        "the lane comes back once the worker really finishes"
    );
}

#[test]
fn file_preflight_returns_only_file_metadata_and_cache_identity() {
    let path = fixtures::write_temp_fixture("obj", fixtures::triangle_obj());
    let plan = prepare_file_thumbnail_render(&path)
        .expect("supported mesh file should produce a render plan");
    let expected_metadata =
        cache::test_support::thumbnail_file_metadata(&path).expect("fresh metadata");
    assert_eq!(plan.metadata, expected_metadata);
    assert_eq!(
        plan.cache_key,
        cache::test_support::thumbnail_file_cache_key(&path, &expected_metadata),
        "preflight owns cache identity; the request object owns the deadline"
    );
    drop(fs::remove_file(path));
}

#[test]
fn stream_preflight_returns_only_format_and_cache_identity() {
    let bytes = fixtures::triangle_obj();
    let plan = prepare_stream_thumbnail_render(Some("obj"), bytes)
        .expect("supported thumbnail stream should produce a render plan");
    assert_eq!(
        plan.kind,
        FormatKind::Obj,
        "preflight owns format inference; the request object owns the deadline"
    );
    assert_eq!(
        plan.cache_key,
        cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, bytes),
        "preflight owns cache identity; the request object owns the deadline"
    );
}

#[test]
fn mixed_folder_noise_is_rejected_before_thumbnail_worker_startup() {
    assert!(matches!(
        prepare_file_thumbnail_render(Path::new("mixed-folder/readme.txt")),
        Err(FileThumbnailPreflightError::UnsupportedExtension)
    ));
}

#[test]
fn stream_thumbnail_format_preflight_runs_before_worker_startup() {
    assert!(matches!(
        prepare_stream_thumbnail_render(None, b"not a mesh"),
        Err(StreamThumbnailPreflightError::Format(_))
    ));

    let plan = prepare_stream_thumbnail_render(Some("obj"), fixtures::triangle_obj())
        .expect("supported OBJ bytes should infer before worker startup");
    assert_eq!(plan.kind, FormatKind::Obj);
}

#[test]
fn thumbnail_job_gate_times_out_when_all_permits_are_busy() {
    let gate = concurrency::ThumbnailJobGate::new(1);
    let held_permit = gate
        .acquire_timeout(Duration::from_millis(10))
        .expect("first gate permit should be available");

    let start = Instant::now();
    let second = gate.acquire_timeout(Duration::from_millis(20));
    assert!(second.is_none());
    assert!(start.elapsed() >= Duration::from_millis(20));
    drop(held_permit);
}

#[test]
fn thumbnail_job_gate_releases_permits_after_drop() {
    let gate = concurrency::ThumbnailJobGate::new(1);
    {
        let permit = gate.acquire_timeout(Duration::from_millis(10));
        assert!(permit.is_some());
    }

    let reacquired = gate.acquire_timeout(Duration::from_millis(10));
    assert!(reacquired.is_some());
}

#[test]
fn inflight_thumbnail_coalesces_duplicate_requests() {
    let bytes = fixtures::triangle_obj();
    let key = ThumbnailRequestKey::Stream {
        cache_key: cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, bytes),
        size_px: 96,
        background: [0; 4],
    };
    let run_count = Arc::new(AtomicUsize::new(0));
    let (leader_in_render_tx, leader_in_render_rx) = std::sync::mpsc::channel::<()>();
    let (release_leader, wait_for_release) = std::sync::mpsc::channel::<()>();
    let leader_key = key.clone();
    let leader_count = run_count.clone();
    let leader = thread::spawn(move || {
        render_coalesced_thumbnail(leader_key, TEST_WAIT, move || {
            leader_count.fetch_add(1, Ordering::SeqCst);
            let _ignored = leader_in_render_tx.send(());
            let _ignored = wait_for_release.recv_timeout(TEST_WAIT);
            ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4])
        })
    });
    leader_in_render_rx
        .recv_timeout(TEST_WAIT)
        .expect("leader should enter its render closure");

    let (follower_waiting_tx, follower_waiting_rx) = std::sync::mpsc::channel::<()>();
    let follower_key = key;
    let follower_count = run_count.clone();
    let follower = thread::spawn(move || {
        concurrency::test_support::render_coalesced_thumbnail_with_follower_notice(
            follower_key,
            TEST_WAIT,
            move || {
                follower_count.fetch_add(1, Ordering::SeqCst);
                ThumbnailAttempt::Bitmap(vec![5, 6, 7, 8])
            },
            move || {
                let _ignored = follower_waiting_tx.send(());
            },
        )
    });
    follower_waiting_rx
        .recv_timeout(TEST_WAIT)
        .expect("duplicate request should join the in-flight render");
    let _ignored = release_leader.send(());

    let left = leader.join().expect("leader should complete");
    let right = follower.join().expect("follower should complete");
    assert_eq!(left, ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4]));
    assert_eq!(right, ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4]));
    assert_eq!(run_count.load(Ordering::SeqCst), 1);
}

#[test]
fn a_finished_inflight_leader_releases_its_key_for_the_next_request() {
    let key = ThumbnailRequestKey::Stream {
        cache_key: cache::ThumbnailStreamCacheKey::new(
            FormatKind::Obj,
            b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
        ),
        size_px: 97,
        background: [0; 4],
    };
    let first = render_coalesced_thumbnail(key.clone(), TEST_WAIT, || {
        ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4])
    });
    assert_eq!(first, ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4]));
    let runs = Arc::new(AtomicUsize::new(0));
    let second_runs = runs.clone();
    let second = render_coalesced_thumbnail(key, TEST_WAIT, move || {
        second_runs.fetch_add(1, Ordering::SeqCst);
        ThumbnailAttempt::Bitmap(vec![5, 6, 7, 8])
    });
    assert_eq!(second, ThumbnailAttempt::Bitmap(vec![5, 6, 7, 8]));
    assert_eq!(
        runs.load(Ordering::SeqCst),
        1,
        "a finished leader must remove its in-flight key so the next request renders"
    );
}

#[test]
fn inflight_thumbnail_follower_timeout_reports_transient_failure_without_duplicate_render() {
    let bytes = fixtures::triangle_obj();
    let key = ThumbnailRequestKey::Stream {
        cache_key: cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, bytes),
        size_px: 128,
        background: [0; 4],
    };
    let run_count = Arc::new(AtomicUsize::new(0));

    // The in-flight entry exists before the render closure runs.
    let (leader_in_render_tx, leader_in_render_rx) = std::sync::mpsc::channel::<()>();
    let (release_leader, wait_for_release) = std::sync::mpsc::channel::<()>();
    let leader_key = key.clone();
    let leader_count = run_count.clone();
    let leader = thread::spawn(move || {
        render_coalesced_thumbnail(leader_key, TEST_WAIT, move || {
            leader_count.fetch_add(1, Ordering::SeqCst);
            let _ignored = leader_in_render_tx.send(());
            let _ignored = wait_for_release.recv_timeout(TEST_WAIT);
            ThumbnailAttempt::Bitmap(vec![9, 8, 7, 6])
        })
    });

    leader_in_render_rx
        .recv_timeout(TEST_WAIT)
        .expect("leader should enter its render closure and register the in-flight entry");
    let follower_key = key.clone();
    let follower_count = run_count.clone();
    let follower = thread::spawn(move || {
        render_coalesced_thumbnail(follower_key, Duration::from_millis(10), move || {
            follower_count.fetch_add(1, Ordering::SeqCst);
            ThumbnailAttempt::Bitmap(vec![5, 4, 3, 2])
        })
    });
    let follower = follower.join().expect("follower should complete");
    let _ignored = release_leader.send(());
    let leader = leader.join().expect("leader should complete");

    assert_eq!(leader, ThumbnailAttempt::Bitmap(vec![9, 8, 7, 6]));
    // An invented bitmap would be cached by Explorer as the file's icon.
    assert_eq!(follower, ThumbnailAttempt::TransientFailure);
    assert_eq!(run_count.load(Ordering::SeqCst), 1);
}

#[test]
fn oversize_obj_stream_returns_placeholder_via_size_guard_before_parser() {
    let mut bytes = vec![b' '; MAX_THUMBNAIL_INPUT_BYTES + 1];
    bytes[..15].copy_from_slice(b"v not-a-number\n");

    let result = render_thumbnail_bytes(Some("obj"), &bytes, ThumbnailSpec::default());
    assert!(matches!(
        result,
        Err(ThumbnailError::Format(FormatError::TooLarge { .. }))
    ));

    let spec = ThumbnailSpec {
        size_px: 16,
        ..Default::default()
    };
    let pixels = render_thumbnail_or_placeholder(Some("obj"), &bytes, spec);
    assert_eq!(pixels, placeholder_thumbnail(spec));
}

#[test]
fn opened_file_size_recheck_rejects_a_stale_under_cap_preflight() {
    let path = fixtures::write_temp_fixture("grown-thumbnail.stl", b"old");
    let old_preflight = cache::test_support::thumbnail_file_metadata(&path).expect("old metadata");
    let file = fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("open for growth");
    file.set_len(MAX_THUMBNAIL_FILE_BYTES as u64 + 1)
        .expect("grow sparse fixture above the thumbnail cap");
    drop(file);

    assert!(old_preflight.byte_len < MAX_THUMBNAIL_FILE_BYTES as u64);
    match read_opened_file_bytes_with_limit(&path, MAX_THUMBNAIL_FILE_BYTES as u64) {
        Err(FormatError::TooLarge { bytes, limit }) => {
            assert_eq!(bytes, MAX_THUMBNAIL_FILE_BYTES as u64 + 1);
            assert_eq!(limit, MAX_THUMBNAIL_FILE_BYTES as u64);
        }
        Err(error) => panic!("unexpected source error: {error:?}"),
        Ok(_) => panic!("fresh opened length must not be hidden by old preflight bytes"),
    }
    drop(fs::remove_file(path));
}
