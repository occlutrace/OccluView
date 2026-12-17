//! Test-only helpers on the production `AlignWorker` type.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::{AlignCompletion, AlignOutcome, AlignWorker};

impl AlignWorker {
    /// Start an align worker without a repaint context.
    pub fn spawn() -> Self {
        Self::spawn_inner(None)
    }

    /// Waits until the worker has no queued or running job, bounded by `timeout`.
    pub fn wait_until_idle(&self, timeout: Duration) -> bool {
        let Ok(state) = self.queue.state.lock() else {
            return self.has_failed();
        };
        let Ok((state, _)) = self.queue.wake.wait_timeout_while(state, timeout, |state| {
            !self.has_failed()
                && (!state.jobs.is_empty()
                    || self.busy.load(std::sync::atomic::Ordering::SeqCst) > 0)
        }) else {
            return self.has_failed();
        };
        self.has_failed()
            || (state.jobs.is_empty() && self.busy.load(std::sync::atomic::Ordering::SeqCst) == 0)
    }

    /// Publish a completion as if the worker thread had produced it.
    pub fn publish_for_tests(&self, generation: u64, outcome: AlignOutcome) {
        let request_id = self
            .request_sequence
            .load(std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut published) = self.completions.lock() {
            published.push(AlignCompletion {
                generation,
                request_id,
                outcome,
            });
        }
    }

    /// Poison the worker queue lock and reap the worker thread.
    ///
    /// # Panics
    ///
    /// A helper thread deliberately panics to poison the queue lock; this method
    /// joins it and does not propagate the panic.
    #[allow(
        clippy::expect_used,
        clippy::panic,
        clippy::unwrap_used,
        reason = "Test-support helper compiled for workspace tests."
    )]
    pub fn poison_queue_for_tests(&mut self) {
        let queue = Arc::clone(&self.queue);
        drop(
            thread::spawn(move || {
                let _guard = queue.state.lock().expect("queue lock before poisoning");
                panic!("poison the align worker queue");
            })
            .join(),
        );
        self.queue.wake.notify_one();
        if let Some(handle) = self.handle.take() {
            drop(handle.join());
        }
    }
}
