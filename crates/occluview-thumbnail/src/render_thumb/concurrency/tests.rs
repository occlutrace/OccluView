//! Poisoned locks, renderer panics, stalled workers, arrival order, and lane capacity.

use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use super::job_gate::default_thumbnail_job_capacity;
use super::renderer_pool::{ThumbnailRendererLease, default_thumbnail_renderer_pool_size};
use super::*;

mod capacity_tests {
    use super::*;

    #[test]
    fn shell_renderer_parallelism_stays_inside_the_process_budget() {
        // Bounds, not exact values, so budget tuning keeps this valid.
        let renderers = default_thumbnail_renderer_pool_size();
        assert!(
            (1..=2).contains(&renderers),
            "expected one wgpu device per surrogate process; {renderers} is \
             a different design"
        );
        let lanes = default_thumbnail_job_capacity();
        assert!(
            (8..=16).contains(&lanes),
            "Explorer requests a folder concurrently and gives up after six \
             seconds; {lanes} lanes is outside that balance"
        );
    }

    #[test]
    fn queued_thumbnail_jobs_acquire_in_arrival_order() {
        let gate = Arc::new(ThumbnailJobGate::new(1));
        let held = gate
            .acquire_timeout(Duration::from_millis(10))
            .expect("initial permit");
        let (order_tx, order_rx) = mpsc::channel();
        let (release_first_tx, release_first_rx) = mpsc::channel();
        let (first_queued_tx, first_queued_rx) = mpsc::channel();
        let (second_queued_tx, second_queued_rx) = mpsc::channel();

        let first_gate = gate.clone();
        let first_tx = order_tx.clone();
        let first = std::thread::spawn(move || {
            let _permit = first_gate
                .acquire_timeout_observed(Duration::from_secs(5), || {
                    first_queued_tx
                        .send(())
                        .expect("signal first waiter queued");
                })
                .expect("first queued permit");
            first_tx.send(1_u8).expect("record first acquisition");
            release_first_rx.recv().expect("release first waiter");
        });
        first_queued_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("first waiter must queue");

        let second_gate = gate.clone();
        let second = std::thread::spawn(move || {
            let _permit = second_gate
                .acquire_timeout_observed(Duration::from_secs(5), || {
                    second_queued_tx
                        .send(())
                        .expect("signal second waiter queued");
                })
                .expect("second queued permit");
            order_tx.send(2_u8).expect("record second acquisition");
        });
        second_queued_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("second waiter must queue");

        drop(held);
        assert_eq!(order_rx.recv_timeout(Duration::from_secs(5)), Ok(1));
        assert!(order_rx.recv_timeout(Duration::from_millis(20)).is_err());
        release_first_tx.send(()).expect("release first waiter");
        assert_eq!(order_rx.recv_timeout(Duration::from_secs(5)), Ok(2));
        first.join().expect("first waiter thread");
        second.join().expect("second waiter thread");
    }

    #[test]
    fn a_timed_out_waiter_is_removed_from_the_queue() {
        let gate = ThumbnailJobGate::new(1);
        let held = gate
            .acquire_timeout(Duration::from_millis(10))
            .expect("initial permit");
        assert!(
            gate.acquire_timeout(Duration::from_millis(20)).is_none(),
            "the held lane leaves no second permit"
        );
        assert!(
            gate.waiters_are_empty(),
            "a timed-out waiter must leave the queue so later waiters can pass"
        );
        drop(held);
        let _next = gate
            .acquire_timeout(Duration::from_millis(200))
            .expect("the next acquirer takes the released lane");
    }
}

mod poison_recovery_tests {
    use occluview_render::RenderError;

    use crate::ThumbnailError;

    use super::*;

    fn poison<T>(mutex: &Mutex<T>) {
        drop(panic::catch_unwind(AssertUnwindSafe(|| {
            let _guard = mutex.lock().expect("fresh mutex is not poisoned");
            panic!("intentionally poison the lock for the recovery test");
        })));
        assert!(mutex.is_poisoned(), "the lock should now be poisoned");
    }

    #[test]
    fn lock_recover_returns_the_guard_even_when_poisoned() {
        let mutex = Mutex::new(41u32);
        {
            let mut guard = lock_recover(&mutex);
            *guard += 1;
        }
        poison(&mutex);
        let mut guard = lock_recover(&mutex);
        assert_eq!(*guard, 42);
        *guard = 7;
        assert_eq!(*guard, 7);
    }

    #[test]
    fn poisoned_job_gate_still_acquires_and_releases() {
        let gate = ThumbnailJobGate::new(1);
        gate.poison_state_for_test();

        let permit = gate.acquire_timeout(Duration::from_secs(1));
        assert!(
            permit.is_some(),
            "a poisoned gate must still hand out permits"
        );
        drop(permit);
        let again = gate.acquire_timeout(Duration::from_secs(1));
        assert!(
            again.is_some(),
            "release must not skip on poison, or the gate leaks its only permit"
        );
    }

    #[test]
    fn poisoned_renderer_pool_still_serves_and_returns_renderers() {
        let _guard = occluview_core::test_support::acquire_render_test_guard("thumbnail");
        let pool = ThumbnailRendererPool::new(2);
        poison(&pool.state);

        let renderer = match pool.checkout_renderer_within_budget(Duration::from_secs(20)) {
            Ok(renderer) => renderer,
            Err(ThumbnailError::Render(RenderError::NoAdapter)) => {
                occluview_core::test_support::report_gpu_test_skip(
                    "poisoned_renderer_pool_still_serves_and_returns_renderers",
                    "no GPU adapter",
                );
                return;
            }
            Err(error) => panic!("renderer checkout failed before the poison test: {error}"),
        };
        {
            let lease = ThumbnailRendererLease::new(&pool, renderer);
            drop(lease);
        }
        let idle = lock_recover(&pool.state).idle.len();
        assert_eq!(
            idle, 1,
            "the returned renderer must be reusable, not leaked, after poison"
        );
    }
}

mod bounded_worker_tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::super::{ThumbnailJobGate, ThumbnailJobOutcome, run_thumbnail_job_with_permit};

    #[test]
    fn a_blocked_read_keeps_its_bounded_lane_after_the_caller_times_out() {
        let gate = ThumbnailJobGate::new(1);
        let permit = gate
            .acquire_by(Instant::now() + Duration::from_secs(1))
            .expect("an idle private gate hands out its permit");
        let (read_started_tx, read_started_rx) = mpsc::channel();
        let (release_read_tx, release_read_rx) = mpsc::channel();

        let outcome: ThumbnailJobOutcome<()> =
            run_thumbnail_job_with_permit(permit, Instant::now(), move |_progress| {
                read_started_tx
                    .send(())
                    .expect("the caller is waiting for the read start");
                release_read_rx
                    .recv()
                    .expect("the test releases the blocked read");
            });
        assert!(matches!(outcome, ThumbnailJobOutcome::SetupTimedOut));
        read_started_rx
            .recv()
            .expect("the worker started its bounded read");
        assert!(
            gate.acquire_by(Instant::now()).is_none(),
            "a timed-out caller must not release the worker's lane while IO is blocked"
        );

        release_read_tx
            .send(())
            .expect("release the blocked worker");
        let _regained = gate
            .acquire_by(Instant::now() + Duration::from_secs(1))
            .expect("the lane returns when the worker actually exits");
    }
}

mod panic_recovery_tests {
    use std::time::{Duration, Instant};

    use occluview_formats::FormatKind;

    use crate::render_thumb::ThumbnailAttempt;
    use crate::render_thumb::cache::{ThumbnailRequestKey, ThumbnailStreamCacheKey};

    use super::super::test_support::render_coalesced_thumbnail;
    use super::super::{ThumbnailJobGate, ThumbnailJobOutcome, run_thumbnail_job_with_permit};

    #[test]
    fn a_panicking_worker_releases_its_lane_and_reports_failed() {
        let gate = ThumbnailJobGate::new(1);
        let permit = gate
            .acquire_by(Instant::now() + Duration::from_secs(1))
            .expect("idle gate hands out its permit");
        let outcome: ThumbnailJobOutcome<()> = run_thumbnail_job_with_permit(
            permit,
            Instant::now() + Duration::from_secs(1),
            |_progress| -> () { panic!("worker body panics") },
        );
        assert!(matches!(outcome, ThumbnailJobOutcome::Failed));
        let _regained = gate
            .acquire_by(Instant::now() + Duration::from_secs(1))
            .expect("lane returns after worker panic");
    }

    #[test]
    fn a_panicking_leader_releases_the_inflight_key_for_the_next_request() {
        let key = ThumbnailRequestKey::Stream {
            cache_key: ThumbnailStreamCacheKey::new(FormatKind::Obj, b"v 0 0 0\nf 1 1 1\n"),
            size_px: 32,
            background: [0; 4],
        };
        let panicked = render_coalesced_thumbnail(
            key.clone(),
            Duration::from_secs(1),
            || -> ThumbnailAttempt { panic!("leader render panics") },
        );
        assert_eq!(panicked, ThumbnailAttempt::TransientFailure);
        let rendered = render_coalesced_thumbnail(key, Duration::from_secs(1), || {
            ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4])
        });
        assert_eq!(rendered, ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4]));
    }
}

mod renderer_pool_recovery_tests {
    use std::time::{Duration, Instant};

    use occluview_render::{AdapterPolicy, RenderDeadline, RenderError};

    use crate::ThumbnailError;

    use super::{ThumbnailRendererPool, lock_recover};

    fn refuses(
        _deadline: RenderDeadline,
        _adapter_policy: AdapterPolicy,
    ) -> Result<occluview_render::Offscreen, ThumbnailError> {
        Err(ThumbnailError::Render(RenderError::NoAdapter))
    }

    fn panics(
        _deadline: RenderDeadline,
        _adapter_policy: AdapterPolicy,
    ) -> Result<occluview_render::Offscreen, ThumbnailError> {
        panic!("a driver reset during device creation");
    }

    #[test]
    fn a_refused_create_leaves_the_pool_able_to_try_again() {
        let pool = ThumbnailRendererPool::with_create(1, refuses);
        for _ in 0..3 {
            assert!(
                pool.checkout_renderer_within_budget(Duration::from_millis(50))
                    .is_err(),
                "the create refuses, so the checkout must too"
            );
        }
    }

    #[test]
    fn a_panicking_create_leaves_the_pool_able_to_try_again() {
        let pool = ThumbnailRendererPool::with_create(1, panics);
        for attempt in 0..3 {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                pool.checkout_renderer_within_budget(Duration::from_millis(50))
            }));
            assert!(
                outcome.is_err(),
                "attempt {attempt} must surface the panic, not a timeout: the \
                 slot was not given back"
            );
        }
    }

    /// The wait is bounded, so a missing renderer cannot park a request.
    #[test]
    fn waiting_for_a_renderer_gives_up_instead_of_parking_the_lane() {
        let pool = ThumbnailRendererPool::with_create(1, refuses);
        {
            let mut state = lock_recover(&pool.state);
            state.total_renderers = 1;
        }
        let started = Instant::now();
        let outcome = pool.checkout_renderer_within_budget(Duration::from_millis(120));
        assert!(outcome.is_err(), "the wait must expire, not block");
        let waited = started.elapsed();
        assert!(
            waited >= Duration::from_millis(100) && waited < Duration::from_secs(30),
            "expired at the budget, not early and not never: {waited:?}"
        );
    }

    #[test]
    fn discarded_renderer_releases_pool_capacity() {
        let pool = ThumbnailRendererPool::new(2);
        {
            let mut state = lock_recover(&pool.state);
            state.total_renderers = 1;
        }

        pool.discard_renderer();

        assert_eq!(lock_recover(&pool.state).total_renderers, 0);
    }

    #[test]
    fn an_expired_checkout_does_not_use_or_retire_an_idle_renderer() {
        let _guard = occluview_core::test_support::acquire_render_test_guard("thumbnail");
        let pool = ThumbnailRendererPool::new(1);
        let renderer = match pool.checkout_renderer_within_budget(Duration::from_secs(20)) {
            Ok(renderer) => renderer,
            Err(ThumbnailError::Render(RenderError::NoAdapter)) => {
                occluview_core::test_support::report_gpu_test_skip(
                    "an_expired_checkout_does_not_use_or_retire_an_idle_renderer",
                    "no GPU adapter",
                );
                return;
            }
            Err(error) => panic!("unexpected renderer checkout failure: {error:?}"),
        };
        drop(super::ThumbnailRendererLease::new(&pool, renderer));

        let outcome = pool.with_renderer(
            RenderDeadline::after(Duration::ZERO),
            AdapterPolicy::FallbackOnly,
            |_| Ok(7_u8),
        );
        assert!(
            matches!(
                outcome,
                Err(ThumbnailError::Render(RenderError::ReadbackTimeout { .. }))
            ),
            "an expired checkout must time out: {outcome:?}"
        );
        let state = lock_recover(&pool.state);
        assert_eq!(state.total_renderers, 1, "the pool keeps the renderer");
        assert_eq!(
            state.idle.len(),
            1,
            "the expired checkout must leave the idle renderer parked"
        );
    }

    #[test]
    fn a_panicking_render_retires_its_device_instead_of_reusing_it() {
        let _guard = occluview_core::test_support::acquire_render_test_guard("thumbnail");
        let pool = ThumbnailRendererPool::new(1);
        let renderer = match pool.checkout_renderer_within_budget(Duration::from_secs(20)) {
            Ok(renderer) => renderer,
            Err(ThumbnailError::Render(RenderError::NoAdapter)) => {
                occluview_core::test_support::report_gpu_test_skip(
                    "a_panicking_render_retires_its_device_instead_of_reusing_it",
                    "no GPU adapter",
                );
                return;
            }
            Err(error) => panic!("renderer checkout failed before the panic test: {error}"),
        };
        drop(super::ThumbnailRendererLease::new(&pool, renderer));

        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pool.with_renderer(
                RenderDeadline::after(Duration::from_secs(20)),
                AdapterPolicy::FallbackOnly,
                |_| -> Result<(), ThumbnailError> { panic!("a device fault mid-render") },
            )
        }));
        assert!(panicked.is_err(), "the panic must reach the caller");

        let state = lock_recover(&pool.state);
        assert!(
            state.idle.is_empty() && state.total_renderers == 0,
            "the suspect device must be retired, not parked: idle={} total={}",
            state.idle.len(),
            state.total_renderers
        );
    }

    #[test]
    fn a_failed_render_retires_its_device_instead_of_returning_it() {
        let _guard = occluview_core::test_support::acquire_render_test_guard("thumbnail");
        let pool = ThumbnailRendererPool::new(1);
        let renderer = match pool.checkout_renderer_within_budget(Duration::from_secs(20)) {
            Ok(renderer) => renderer,
            Err(ThumbnailError::Render(RenderError::NoAdapter)) => {
                occluview_core::test_support::report_gpu_test_skip(
                    "a_failed_render_retires_its_device_instead_of_returning_it",
                    "no GPU adapter",
                );
                return;
            }
            Err(error) => panic!("renderer checkout failed before the error test: {error}"),
        };
        drop(super::ThumbnailRendererLease::new(&pool, renderer));

        let result = pool.with_renderer(
            RenderDeadline::after(Duration::from_secs(20)),
            AdapterPolicy::FallbackOnly,
            |_| -> Result<(), ThumbnailError> {
                Err(ThumbnailError::Render(RenderError::Surface(
                    "a device fault mid-render".to_string(),
                )))
            },
        );
        assert!(result.is_err(), "the render error must reach the caller");

        let state = lock_recover(&pool.state);
        assert!(
            state.idle.is_empty() && state.total_renderers == 0,
            "the failed device must be retired, not parked: idle={} total={}",
            state.idle.len(),
            state.total_renderers
        );
    }
}

mod one_budget_tests {
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};

    use super::super::job_gate::default_thumbnail_job_capacity;
    use super::super::test_support::run_thumbnail_job_within_observed;
    use super::super::{ThumbnailJobGate, ThumbnailJobOutcome};

    #[test]
    fn a_wait_for_a_slot_comes_out_of_the_request_budget() {
        let budget = Duration::from_millis(600);
        let gate = Arc::new(ThumbnailJobGate::new(default_thumbnail_job_capacity()));
        let capacity = default_thumbnail_job_capacity();
        let hold_deadline = Instant::now() + Duration::from_secs(30);
        let mut held = Vec::new();
        while held.len() < capacity && Instant::now() < hold_deadline {
            if let Some(permit) = gate.acquire_timeout(Duration::from_millis(50)) {
                held.push(permit);
            }
        }
        assert_eq!(
            held.len(),
            capacity,
            "the test must hold every lane to force the slot wait"
        );
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_thread = std::thread::spawn(move || {
            release_rx.recv().expect("release held permits");
            drop(held);
        });
        let (work_started_tx, work_started_rx) = mpsc::channel::<()>();
        let (work_release_tx, work_release_rx) = mpsc::channel::<()>();
        let (queued_tx, queued_rx) = mpsc::channel::<()>();
        let (outcome_tx, outcome_rx) = mpsc::channel();
        let job_gate = Arc::clone(&gate);
        let job = std::thread::spawn(move || {
            let outcome: ThumbnailJobOutcome<()> = run_thumbnail_job_within_observed(
                &job_gate,
                budget,
                move || queued_tx.send(()).expect("signal job waiter queued"),
                move |_progress| {
                    work_started_tx.send(()).expect("signal work start");
                    work_release_rx.recv().expect("release work");
                },
            );
            outcome_tx.send(outcome).expect("send outcome");
        });
        queued_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("job waiter must queue");
        let started = Instant::now();
        release_tx.send(()).expect("release the slot");
        work_started_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("work must start after the slot frees");
        let outcome = outcome_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("job must finish within its budget");
        let elapsed = started.elapsed();
        work_release_tx.send(()).expect("release the work");
        job.join().expect("job thread");
        release_thread.join().expect("release thread");
        assert!(
            matches!(
                outcome,
                ThumbnailJobOutcome::SetupTimedOut | ThumbnailJobOutcome::RenderTimedOut
            ),
            "the work outlasts the budget, so the caller must give up"
        );
        assert!(
            elapsed < budget + Duration::from_millis(250),
            "one budget of {budget:?} was spent twice: {elapsed:?}"
        );
    }
}
