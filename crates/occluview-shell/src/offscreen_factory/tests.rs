use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use super::{
    answer_by, discard_shared_shell_offscreen, lock_by, shared_shell_offscreen,
    shared_shell_offscreen_slot,
};
use crate::ShellError;

#[test]
fn the_shared_renderer_is_reused_until_it_is_discarded() {
    let _guard = occluview_core::test_support::acquire_render_test_guard("shell");
    let first = shared_shell_offscreen().expect("first renderer");
    let reused = shared_shell_offscreen().expect("reused renderer");
    assert!(
        Arc::ptr_eq(&first, &reused),
        "consecutive calls share one renderer"
    );

    discard_shared_shell_offscreen(&first);
    let replacement = shared_shell_offscreen().expect("replacement renderer");
    discard_shared_shell_offscreen(&first);
    let kept = shared_shell_offscreen().expect("kept renderer");
    assert!(
        Arc::ptr_eq(&replacement, &kept),
        "a stale handle must not retire the replacement"
    );
}

#[test]
fn a_held_render_lock_is_given_up_at_the_deadline() {
    let lock = Arc::new(Mutex::new(()));
    let (held, is_held) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let holder = lock.clone();
    let thread = std::thread::spawn(move || {
        let _guard = holder.lock().expect("free lock");
        held.send(()).expect("test thread waits");
        // Bounded, so that a lock that ignores its deadline fails instead of hanging.
        let _released_or_gave_up = released.recv_timeout(Duration::from_secs(2));
    });
    is_held.recv().expect("holder runs");

    let waited = lock_by(&lock, Instant::now() + Duration::from_millis(50));
    assert!(waited.is_err(), "the holder has not let go");
    release.send(()).expect("holder waits");
    thread.join().expect("holder ends");
    assert!(lock_by(&lock, Instant::now() + Duration::from_millis(50)).is_ok());
}

#[test]
fn a_renderer_that_does_not_answer_is_given_up_at_the_deadline() {
    let (_never, unanswered) = mpsc::channel::<()>();
    let soon = Instant::now() + Duration::from_millis(50);
    let answer: Result<(), ShellError> = answer_by(soon, move || {
        let _late = unanswered.recv_timeout(Duration::from_secs(2));
        Ok(())
    });
    assert!(answer.is_err(), "the job takes forty times the wait");
    let later = Instant::now() + Duration::from_secs(20);
    assert_eq!(answer_by(later, || Ok(7)).expect("an answer in time"), 7);
}

#[test]
fn retiring_a_renderer_does_not_wait_for_a_held_slot() {
    let _guard = occluview_core::test_support::acquire_render_test_guard("shell");
    let renderer = shared_shell_offscreen().expect("renderer");
    let (held, is_held) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _slot = shared_shell_offscreen_slot()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        held.send(()).expect("test thread waits");
        // Bounded, so that a wait without a deadline fails instead of hanging.
        released.recv_timeout(Duration::from_secs(3)).is_ok()
    });
    is_held.recv().expect("holder runs");

    discard_shared_shell_offscreen(&renderer);
    let _holder_may_be_gone = release.send(());

    assert!(
        holder.join().expect("holder ends"),
        "retiring the renderer waited until the slot was let go"
    );
}
