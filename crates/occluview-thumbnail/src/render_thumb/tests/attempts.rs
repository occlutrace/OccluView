//! Thumbnail attempt classification and retry behavior.

use std::sync::mpsc;
use std::thread;

use crate::placeholder::PlaceholderKind;

use super::*;

fn spec_64() -> ThumbnailSpec {
    ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    }
}

fn expired_request_start() -> Instant {
    Instant::now()
        .checked_sub(Duration::from_millis(10))
        .expect("the process lifetime exceeds ten milliseconds")
}

#[test]
fn shell_request_anchors_response_and_cache_warm_deadlines_at_entry() {
    let started_at = Instant::now();
    let request = ThumbnailRenderRequest::from_started_at(
        started_at,
        Duration::from_millis(20),
        AdapterPolicy::HardwareThenFallback,
    );

    assert_eq!(
        request.response_deadline(),
        started_at + Duration::from_millis(20),
        "queueing, decoding, adapter creation, and readback must share the Shell response deadline"
    );
    assert_eq!(
        request.cache_warm_deadline(),
        started_at + DEFAULT_THUMBNAIL_TIMEOUT,
        "a detached cache warmer is bounded from request entry, not from when rendering starts"
    );
    assert_eq!(
        request.adapter_policy(),
        AdapterPolicy::HardwareThenFallback
    );
}

#[test]
fn a_response_budget_above_the_floor_extends_the_cache_warm_deadline() {
    let started_at = Instant::now();
    let response = DEFAULT_THUMBNAIL_TIMEOUT + Duration::from_secs(1);
    let request = ThumbnailRenderRequest::from_started_at(
        started_at,
        response,
        AdapterPolicy::HardwareThenFallback,
    );

    assert_eq!(
        request.cache_warm_deadline(),
        started_at + response,
        "a response budget longer than the floor must not be shortened for the cache warm"
    );
}

#[test]
fn an_unrepresentable_request_timeout_expires_at_start() {
    let started_at = Instant::now();
    let request = ThumbnailRenderRequest::from_started_at(
        started_at,
        Duration::MAX,
        AdapterPolicy::HardwareThenFallback,
    );

    assert_eq!(request.response_deadline(), started_at);
    assert_eq!(request.cache_warm_deadline(), started_at);
}

#[test]
fn expired_shell_request_never_starts_a_fresh_file_render_budget() {
    let spec = spec_64();
    let mut bytes = fixtures::binary_stl_cube();
    fixtures::tag_stl_header(&mut bytes, b"deadline");
    let path = fixtures::write_temp_fixture("deadline-file-request.stl", &bytes);
    let started_at = expired_request_start();
    let request = ThumbnailRenderRequest::from_started_at(
        started_at,
        Duration::from_millis(1),
        AdapterPolicy::HardwareThenFallback,
    );

    let attempt = try_render_thumbnail_file_with_request(&path, spec, request);

    assert_eq!(attempt, ThumbnailAttempt::TransientFailure);
    drop(fs::remove_file(path));
}

#[test]
fn expired_file_request_does_not_return_a_content_cache_hit() {
    let spec = spec_64();
    let mut bytes = fixtures::binary_stl_cube();
    fixtures::tag_stl_header(&mut bytes, b"latefile");
    let path = fixtures::write_temp_fixture("deadline-file-cache-hit.stl", &bytes);
    let file_bytes = fs::read(&path).expect("fixture bytes");
    let content_key = thumbnail_file_content_key(&path, &file_bytes);
    let cached_pixels = vec![31_u8; usize::from(spec.size_px).pow(2) * 4];
    thumbnail_file_content_cache()
        .lock()
        .expect("content cache lock")
        .insert_with_background(
            content_key,
            spec.size_px,
            thumbnail_background_key(spec.background),
            &cached_pixels,
        );
    let request = ThumbnailRenderRequest::from_started_at(
        expired_request_start(),
        Duration::from_millis(1),
        AdapterPolicy::HardwareThenFallback,
    );

    let attempt = try_render_thumbnail_file_with_request(&path, spec, request);

    assert_eq!(attempt, ThumbnailAttempt::TransientFailure);
    drop(fs::remove_file(path));
}

#[test]
fn expired_shell_stream_request_cannot_reserve_a_new_lane() {
    let request = ThumbnailRenderRequest::from_started_at(
        expired_request_start(),
        Duration::from_millis(1),
        AdapterPolicy::HardwareThenFallback,
    );

    assert!(reserve_thumbnail_stream_job_for_request(request).is_none());
}

#[test]
fn a_reserved_stream_job_renders_its_thumbnail() {
    let spec = spec_64();
    let mut bytes = fixtures::binary_stl_cube();
    fixtures::tag_stl_header(&mut bytes, b"rsv00001");
    let request = ThumbnailRenderRequest::new(LARGE_FIXTURE_RENDER_TIMEOUT);
    let reservation = reserve_thumbnail_stream_job_for_request(request)
        .expect("the shared job gate should have a free lane");
    let attempt = try_render_thumbnail_shared_with_reservation(
        Some("stl".to_string()),
        Arc::<[u8]>::from(bytes),
        spec,
        reservation,
    );

    let ThumbnailAttempt::Bitmap(pixels) = attempt else {
        panic!("a reserved stream job must return a bitmap");
    };
    assert_ne!(
        pixels,
        placeholder_thumbnail(spec),
        "a reserved lane must render the cube, not a placeholder"
    );
}

#[test]
fn expired_shell_stream_request_never_starts_a_fresh_render_budget() {
    let mut bytes = fixtures::binary_stl_cube();
    fixtures::tag_stl_header(&mut bytes, b"deadline");
    let request = ThumbnailRenderRequest::from_started_at(
        expired_request_start(),
        Duration::from_millis(1),
        AdapterPolicy::HardwareThenFallback,
    );

    let attempt = try_render_thumbnail_shared_with_request(
        Some("stl".to_string()),
        Arc::<[u8]>::from(bytes),
        spec_64(),
        request,
    );

    assert_eq!(attempt, ThumbnailAttempt::TransientFailure);
}

#[test]
fn expired_stream_request_does_not_return_a_stream_cache_hit() {
    let spec = spec_64();
    let mut bytes = fixtures::binary_stl_cube();
    fixtures::tag_stl_header(&mut bytes, b"latstm01");
    let plan =
        prepare_stream_thumbnail_render(Some("stl"), &bytes).expect("fixture stream preflight");
    let cached_pixels = vec![47_u8; usize::from(spec.size_px).pow(2) * 4];
    thumbnail_stream_cache()
        .lock()
        .expect("stream cache lock")
        .insert_with_background(
            plan.cache_key,
            spec.size_px,
            thumbnail_background_key(spec.background),
            &cached_pixels,
        );
    let request = ThumbnailRenderRequest::from_started_at(
        expired_request_start(),
        Duration::from_millis(1),
        AdapterPolicy::HardwareThenFallback,
    );

    let attempt = try_render_thumbnail_shared_with_request(
        Some("stl".to_string()),
        Arc::<[u8]>::from(bytes),
        spec,
        request,
    );

    assert_eq!(attempt, ThumbnailAttempt::TransientFailure);
}

#[test]
fn live_stream_cache_hit_is_served_without_rendering() {
    let spec = spec_64();
    let mut bytes = fixtures::binary_stl_cube();
    fixtures::tag_stl_header(&mut bytes, b"livehit1");
    let plan =
        prepare_stream_thumbnail_render(Some("stl"), &bytes).expect("fixture stream preflight");
    let cached_pixels = vec![61_u8; usize::from(spec.size_px).pow(2) * 4];
    thumbnail_stream_cache()
        .lock()
        .expect("stream cache lock")
        .insert_with_background(
            plan.cache_key,
            spec.size_px,
            thumbnail_background_key(spec.background),
            &cached_pixels,
        );
    let attempt = try_render_thumbnail_shared_with_request(
        Some("stl".to_string()),
        Arc::<[u8]>::from(bytes),
        spec,
        ThumbnailRenderRequest::new(Duration::from_secs(5)),
    );

    assert_eq!(attempt, ThumbnailAttempt::Bitmap(cached_pixels));
}

#[test]
fn blocked_stream_preflight_stays_bounded_and_a_late_cache_hit_is_fenced() {
    let spec = spec_64();
    let mut bytes = fixtures::binary_stl_cube();
    fixtures::tag_stl_header(&mut bytes, b"lateprep");
    let plan =
        prepare_stream_thumbnail_render(Some("stl"), &bytes).expect("fixture stream preflight");
    let cached_pixels = vec![53_u8; usize::from(spec.size_px).pow(2) * 4];
    thumbnail_stream_cache()
        .lock()
        .expect("stream cache lock")
        .insert_with_background(
            plan.cache_key,
            spec.size_px,
            thumbnail_background_key(spec.background),
            &cached_pixels,
        );

    let gate = concurrency::ThumbnailJobGate::new(1);
    let permit = gate
        .acquire_timeout(Duration::from_secs(1))
        .expect("private gate hands out one permit");
    let request = ThumbnailRenderRequest::from_started_at(
        expired_request_start(),
        Duration::from_millis(1),
        AdapterPolicy::HardwareThenFallback,
    );
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (progress_tx, progress_rx) = mpsc::sync_channel(2);
    let worker = thread::spawn(move || {
        let _permit = permit;
        render_stream_thumbnail_worker(
            StreamThumbnailJob {
                extension: Some("stl".to_string()),
                bytes: Arc::<[u8]>::from(bytes),
                spec,
                request,
            },
            progress_tx,
            move |extension, bytes| {
                entered_tx.send(()).expect("signal preflight entry");
                release_rx.recv().expect("release bounded preflight");
                prepare_stream_thumbnail_render(extension, bytes)
            },
        );
    });

    entered_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("worker entered preflight");
    assert_eq!(gate.active_jobs(), 1, "preflight retains its worker permit");
    release_tx.send(()).expect("release preflight");
    match progress_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("worker completion")
    {
        ThumbnailJobProgress::Finished(attempt) => {
            assert_eq!(attempt, ThumbnailAttempt::TransientFailure);
        }
        ThumbnailJobProgress::Prepared => panic!("expired cache hit must not start rendering"),
    }
    worker.join().expect("preflight worker exits");
    assert_eq!(gate.active_jobs(), 0, "worker releases its permit on exit");
}

#[test]
fn missing_file_is_a_transient_failure_not_a_cacheable_placeholder() {
    let attempt = try_render_thumbnail_file(
        Path::new("/nonexistent/occluview-transient-probe.stl"),
        spec_64(),
        Duration::from_secs(2),
    );
    assert_eq!(attempt, ThumbnailAttempt::TransientFailure);
}

#[test]
fn unsupported_extension_is_a_deterministic_placeholder_verdict() {
    let path = fixtures::write_temp_fixture("verdict-unsupported.xyz", b"not ours");
    let attempt = try_render_thumbnail_file(&path, spec_64(), Duration::from_secs(2));
    assert_eq!(
        attempt,
        ThumbnailAttempt::Bitmap(placeholder_thumbnail(spec_64())),
        "an extension that was never registered reproduces on every retry; cache it"
    );
    drop(fs::remove_file(path));
}

#[test]
fn corrupt_recognized_file_is_a_deterministic_placeholder_verdict() {
    let mut bytes = vec![0u8; 84];
    bytes[80..84].copy_from_slice(&1000u32.to_le_bytes());
    let path = fixtures::write_temp_fixture("verdict-corrupt.stl", &bytes);
    let attempt = try_render_thumbnail_file(&path, spec_64(), Duration::from_secs(10));
    assert_eq!(
        attempt,
        ThumbnailAttempt::Bitmap(placeholder_thumbnail_kind(
            spec_64(),
            PlaceholderKind::Corrupt
        )),
    );
    drop(fs::remove_file(path));
}

#[test]
fn unrecognized_stream_bytes_are_a_deterministic_placeholder_verdict() {
    let attempt = try_render_thumbnail_shared(
        None,
        Arc::<[u8]>::from(&b"\x00\x01\x02\x03 nothing recognizable"[..]),
        spec_64(),
        Duration::from_secs(2),
    );
    assert_eq!(
        attempt,
        ThumbnailAttempt::Bitmap(placeholder_thumbnail(spec_64())),
    );
}

#[test]
fn io_error_mid_decode_is_transient_not_a_cacheable_placeholder() {
    let result = Err(ThumbnailError::Format(FormatError::Io(
        std::io::Error::from(std::io::ErrorKind::PermissionDenied),
    )));
    let source = "file";
    let request = ThumbnailRenderRequest::new(Duration::from_secs(1));
    let outcome =
        ThumbnailJobOutcome::Finished(thumbnail_attempt_for_job_result(result, spec_64(), source));
    let attempt = thumbnail_attempt_for_worker_outcome(outcome, request, source);
    assert_eq!(attempt, ThumbnailAttempt::TransientFailure);
}

#[test]
fn a_finished_bitmap_after_the_response_deadline_is_transient() {
    let request = ThumbnailRenderRequest::from_started_at(
        expired_request_start(),
        Duration::from_millis(1),
        AdapterPolicy::HardwareThenFallback,
    );
    let outcome = ThumbnailJobOutcome::Finished(ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4]));

    let attempt = thumbnail_attempt_for_worker_outcome(outcome, request, "file");

    assert_eq!(attempt, ThumbnailAttempt::TransientFailure);
}

#[test]
fn timed_out_and_failed_worker_outcomes_are_transient() {
    let request = ThumbnailRenderRequest::new(Duration::from_secs(1));
    let outcomes: [ThumbnailJobOutcome<ThumbnailAttempt>; 3] = [
        ThumbnailJobOutcome::SetupTimedOut,
        ThumbnailJobOutcome::RenderTimedOut,
        ThumbnailJobOutcome::Failed,
    ];

    for outcome in outcomes {
        assert_eq!(
            thumbnail_attempt_for_worker_outcome(outcome, request, "file"),
            ThumbnailAttempt::TransientFailure
        );
    }
}

#[test]
fn a_render_error_is_transient_not_a_placeholder_verdict() {
    let result = Err(ThumbnailError::Render(
        occluview_render::RenderError::NoAdapter,
    ));

    let attempt = thumbnail_attempt_for_job_result(result, spec_64(), "file");

    assert_eq!(attempt, ThumbnailAttempt::TransientFailure);
}

#[test]
fn an_unsupported_package_is_transient() {
    let spec = ThumbnailSpec {
        size_px: 32,
        ..Default::default()
    };
    let result = Err(ThumbnailError::Format(FormatError::Deferred {
        format: "3MF",
        reason: "This container is not supported.".to_string(),
    }));
    let source = "file";
    let request = ThumbnailRenderRequest::new(Duration::from_secs(6));
    let outcome =
        ThumbnailJobOutcome::Finished(thumbnail_attempt_for_job_result(result, spec, source));
    let attempt = thumbnail_attempt_for_worker_outcome(outcome, request, source);
    assert!(
        matches!(attempt, ThumbnailAttempt::TransientFailure),
        "unsupported format support follows the deferred thumbnail contract"
    );
}

#[test]
fn contended_deadline_is_transient_for_the_shell_but_placeholder_for_the_cli() {
    let spec = spec_64();
    let bytes = fixtures::binary_stl_cube();
    let shell_path = fixtures::write_temp_fixture("verdict-contended-shell.stl", &bytes);
    let cli_path = fixtures::write_temp_fixture("verdict-contended-cli.stl", &bytes);

    let shell = try_render_thumbnail_file(&shell_path, spec, Duration::ZERO);
    assert_eq!(shell, ThumbnailAttempt::TransientFailure);

    let cli = render_thumbnail_file_or_placeholder_with_timeout(&cli_path, spec, Duration::ZERO);
    assert_eq!(cli, placeholder_thumbnail(spec));

    drop(fs::remove_file(shell_path));
    drop(fs::remove_file(cli_path));
}

#[test]
fn transient_failure_still_heals_from_the_background_render_on_retry() {
    let spec = spec_64();
    let mut bytes = fixtures::large_binary_stl_tessellated_plane(4 * 1024 * 1024);
    fixtures::tag_stl_header(&mut bytes, b"heal0001");
    let path = fixtures::write_temp_fixture("verdict-heals.stl", &bytes);
    let metadata = cache::test_support::thumbnail_file_metadata(&path).expect("fixture metadata");
    let key = cache::test_support::thumbnail_file_cache_key(&path, &metadata);

    let (_early, gate) =
        render_file_worker_with_private_gate_and_gate(&path, spec, Duration::from_millis(20));
    let permit = gate
        .acquire_timeout(Duration::from_secs(30))
        .expect("the background render must finish and release its lane");
    drop(permit);
    assert!(
        thumbnail_file_cache()
            .lock()
            .ok()
            .and_then(|mut cache| cache.get(&key, spec.size_px))
            .is_some(),
        "the background render must populate the file cache"
    );
    let healed = render_file_worker_with_private_gate(&path, spec, Duration::from_secs(5));
    assert!(
        matches!(&healed, ThumbnailAttempt::Bitmap(_)),
        "a retry must serve the cached render"
    );
    let healed = healed.into_pixels_or_placeholder(spec);
    assert_ne!(
        healed,
        placeholder_thumbnail(spec),
        "the healed bitmap must be the real render, not a placeholder"
    );
    drop(fs::remove_file(path));
}

#[test]
fn inflight_followers_inherit_the_leaders_transient_failure() {
    let bytes = b"v 0 0 0\nv 2 0 0\nv 0 2 0\nf 1 2 3\n";
    let key = ThumbnailRequestKey::Stream {
        cache_key: cache::ThumbnailStreamCacheKey::new(occluview_formats::FormatKind::Obj, bytes),
        size_px: 61,
        background: [0; 4],
    };
    let (leader_entered_tx, leader_entered_rx) = mpsc::channel::<()>();
    let (release_leader_tx, release_leader_rx) = mpsc::channel::<()>();
    let leader_key = key.clone();
    let leader = thread::spawn(move || {
        render_coalesced_thumbnail(leader_key, Duration::from_millis(250), move || {
            let _ignored = leader_entered_tx.send(());
            let _ignored = release_leader_rx.recv();
            ThumbnailAttempt::TransientFailure
        })
    });

    leader_entered_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("leader should enter its render closure");
    let (follower_waiting_tx, follower_waiting_rx) = mpsc::channel::<()>();
    let follower = thread::spawn(move || {
        concurrency::test_support::render_coalesced_thumbnail_with_follower_notice(
            key,
            Duration::from_millis(500),
            || ThumbnailAttempt::Bitmap(vec![7, 7, 7, 7]),
            move || {
                let _ignored = follower_waiting_tx.send(());
            },
        )
    });
    follower_waiting_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("follower should join the in-flight render");
    let _ignored = release_leader_tx.send(());

    let follower = follower.join().expect("follower should complete");
    assert_eq!(
        leader.join().expect("leader should complete"),
        ThumbnailAttempt::TransientFailure
    );
    assert_eq!(follower, ThumbnailAttempt::TransientFailure);
}
