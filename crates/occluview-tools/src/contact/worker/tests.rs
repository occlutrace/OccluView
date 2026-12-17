//! Tests for the contact worker's queue, generations, and refusals.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use occluview_align::CancelFlag;
use occluview_contact::{ContactSettings, SEARCH_RADIUS_MM};

use super::test_support::{WorkerShared, run_worker_with_hooks, signal_waiters};
use super::*;

mod handoff;
mod locks;
mod queue;

/// A flat square, two triangles, all vertices on `z`, in world coordinates.
fn plate(z: f32, size: f32) -> (Arc<Vec<f32>>, Arc<Vec<u32>>) {
    let positions = Arc::new(vec![0.0, 0.0, z, size, 0.0, z, size, size, z, 0.0, size, z]);
    let indices = Arc::new(vec![0, 1, 2, 0, 2, 3]);
    (positions, indices)
}

fn job_keys(offset: u64, flatten: bool) -> ContactJobKeys {
    ContactJobKeys {
        subject: (1, 2),
        antagonist: (3, offset),
        flatten_patches: flatten,
    }
}

fn make_job(worker: &ContactWorker, offset: u64, z_gap: f32) -> ContactJob {
    let (subject_positions, subject_indices) = plate(0.0, 1.0);
    let (antagonist_positions, antagonist_indices) = plate(z_gap, 1.0);
    ContactJob {
        generation: worker.generation(),
        request_id: 0,
        keys: job_keys(offset, false),
        subject_positions,
        subject_indices,
        antagonist_positions,
        antagonist_indices,
        settings: ContactSettings {
            search_radius_mm: SEARCH_RADIUS_MM,
            flatten_patches: false,
        },
    }
}

fn completion_for(worker: &ContactWorker, offset: u64, z_gap: f32) -> ContactCompletion {
    let job = make_job(worker, offset, z_gap);
    let outcome = execute(&job, &CancelFlag::new());
    ContactCompletion {
        generation: job.generation,
        request_id: job.request_id,
        keys: job.keys,
        outcome,
    }
}

/// Wait up to `deadline` for one completion to drain.
fn wait_for_completion(worker: &ContactWorker, deadline: Duration) -> Option<ContactCompletion> {
    let deadline = Instant::now() + deadline;
    loop {
        let drained = worker.drain();
        if let Some(completion) = drained.into_iter().next() {
            return Some(completion);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || !worker.wait_for_output(remaining) || worker.has_failed() {
            return None;
        }
    }
}

fn spawn_gated_worker(
    thread_name: &'static str,
) -> (ContactWorker, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let worker = ContactWorker::spawn_with(move |queue, completions, running, busy, failed| {
        thread::Builder::new()
            .name(thread_name.into())
            .spawn(move || {
                run_guarded(&failed, || {
                    run_worker_with_hooks(
                        WorkerShared {
                            queue: &queue,
                            completions: &completions,
                            running: &running,
                            busy: &busy,
                            failed: &failed,
                        },
                        || {},
                        move || {
                            let _ignored = started_tx.send(());
                            let _ignored = release_rx.recv();
                        },
                        || {},
                    );
                });
                signal_waiters(&queue);
            })
    });
    (worker, started_rx, release_tx)
}
