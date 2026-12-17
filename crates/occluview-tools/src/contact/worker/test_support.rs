//! Test-only helpers on the production `ContactWorker` type.

use std::io;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, AtomicU64};
#[cfg(test)]
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(test)]
use occluview_align::CancelFlag;

#[cfg(test)]
use super::{BusyGuard, ContactJob, execute, mark_failed};
use super::{ContactCompletion, ContactWorker, JobQueue, run_guarded};

pub(super) fn signal_waiters(queue: &JobQueue) {
    if let Ok(_state) = queue.state.lock() {
        queue.wake.notify_all();
    }
}

#[cfg(test)]
pub(super) struct WorkerShared<'a> {
    pub(super) queue: &'a Arc<JobQueue>,
    pub(super) completions: &'a Arc<Mutex<Vec<ContactCompletion>>>,
    pub(super) running: &'a Arc<Mutex<Option<CancelFlag>>>,
    pub(super) busy: &'a Arc<AtomicU64>,
    pub(super) failed: &'a Arc<AtomicBool>,
}

#[cfg(test)]
pub(super) fn run_worker_with_hooks<AfterDequeue, AfterRunning, AfterJob>(
    shared: WorkerShared<'_>,
    mut after_dequeue: AfterDequeue,
    mut after_running: AfterRunning,
    mut after_job: AfterJob,
) where
    AfterDequeue: FnMut(),
    AfterRunning: FnMut(),
    AfterJob: FnMut(),
{
    let WorkerShared {
        queue,
        completions,
        running,
        busy,
        failed,
    } = shared;
    loop {
        let (job, cancel, busy_guard) = {
            let Ok(mut state) = queue.state.lock() else {
                mark_failed(failed, "contact queue lock poisoned");
                return;
            };
            while state.jobs.is_empty() && !state.shutdown {
                let Ok(next) = queue.wake.wait(state) else {
                    mark_failed(failed, "contact queue wait failed");
                    return;
                };
                state = next;
            }
            if state.shutdown {
                return;
            }
            let Some(job) = state.jobs.pop_front() else {
                continue;
            };
            after_dequeue();
            let cancel = CancelFlag::new();
            let Ok(mut slot) = running.lock() else {
                mark_failed(failed, "contact running-job lock poisoned");
                return;
            };
            *slot = Some(cancel.clone());
            drop(slot);
            (job, cancel, BusyGuard::new(busy))
        };
        after_running();
        let outcome = execute(&job, &cancel);
        let abandoned = cancel.is_cancelled();
        let Ok(mut slot) = running.lock() else {
            mark_failed(failed, "contact running-job lock poisoned");
            return;
        };
        *slot = None;
        drop(slot);
        if abandoned {
            drop(busy_guard);
            after_job();
            continue;
        }
        let Ok(mut published) = completions.lock() else {
            mark_failed(failed, "contact completion lock poisoned");
            drop(busy_guard);
            after_job();
            return;
        };
        published.push(ContactCompletion {
            generation: job.generation,
            request_id: job.request_id,
            keys: job.keys,
            outcome,
        });
        drop(published);
        drop(busy_guard);
        after_job();
    }
}

impl ContactWorker {
    #[cfg(test)]
    #[must_use]
    pub(super) fn latest_request(&self) -> Option<u64> {
        match self
            .request_sequence
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            0 => None,
            request => Some(request),
        }
    }

    #[cfg(test)]
    pub(super) fn submit_with_queue_hook<F>(
        &self,
        job: ContactJob,
        before_queue_lock: F,
    ) -> Option<u64>
    where
        F: FnOnce(),
    {
        if self.has_failed() {
            return None;
        }
        before_queue_lock();
        self.submit(job)
    }

    /// Worker whose thread could not be spawned, so every job fails.
    pub fn spawn_failing() -> Self {
        Self::spawn_with(|_, _, _, _, _| Err(io::Error::other("no thread for the test")))
    }

    /// Worker whose first job body panics, marking the worker failed.
    ///
    /// # Panics
    ///
    /// The spawned test worker thread panics while running its first job and when
    /// its queue lock is poisoned; the panic is contained by the worker guard.
    #[allow(
        clippy::expect_used,
        clippy::panic,
        clippy::unwrap_used,
        reason = "Test-support helper compiled for workspace tests."
    )]
    pub fn spawn_panicking() -> Self {
        Self::spawn_with(|queue, _, _, _, failed| {
            thread::Builder::new()
                .name("occluview-contacts-panic-test".into())
                .spawn(move || {
                    run_guarded(&failed, || {
                        let mut state = queue.state.lock().expect("contact queue lock");
                        while state.jobs.is_empty() && !state.shutdown {
                            state = queue.wake.wait(state).expect("contact queue wait");
                        }
                        if state.shutdown {
                            return;
                        }
                        state.jobs.pop_front();
                        drop(state);
                        panic!("a contact job body panicked");
                    });
                    signal_waiters(&queue);
                })
        })
    }

    /// Wait until a completion or worker failure is visible, bounded by `timeout`.
    pub fn wait_for_output(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if self.has_failed()
                || self
                    .completions
                    .lock()
                    .is_ok_and(|completions| !completions.is_empty())
            {
                return true;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            let Ok(state) = self.queue.state.lock() else {
                return false;
            };
            let wait = remaining.min(Duration::from_millis(25));
            let Ok((_state, _)) = self.queue.wake.wait_timeout(state, wait) else {
                return false;
            };
        }
    }

    /// Publish a completion as if the worker thread had produced it.
    pub fn publish_for_tests(&self, completion: ContactCompletion) {
        if let Ok(mut published) = self.completions.lock() {
            published.push(completion);
        }
    }
}
