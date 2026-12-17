//! Test synchronization and environment guards for app tests.

#![allow(
    unsafe_code,
    reason = "edition 2024 environment mutation is serialized by lock_process_env"
)]

use std::ffi::{OsStr, OsString};
use std::sync::{Mutex, MutexGuard, Once};

use crate::sculpt::kernel::BrushMode;

static TRACING_DISPATCH_LOCK: Mutex<()> = Mutex::new(());
static TRACING_GLOBAL: Once = Once::new();
static PROCESS_ENV_LOCK: Mutex<()> = Mutex::new(());

/// Serialize tests that install a thread-local tracing subscriber because
/// subscriber registration rebuilds the process-wide callsite interest cache.
pub fn lock_tracing_dispatch() -> MutexGuard<'static, ()> {
    TRACING_GLOBAL.call_once(|| {
        // A global no-op subscriber keeps lazily registered callsites enabled
        // when another test thread registers one during a scoped subscriber.
        drop(tracing::subscriber::set_global_default(
            tracing_subscriber::registry(),
        ));
    });
    TRACING_DISPATCH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Serialize tests that temporarily mutate process environment variables.
pub fn lock_process_env() -> MutexGuard<'static, ()> {
    PROCESS_ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Restores a process environment variable when dropped.
pub struct ProcessEnvGuard {
    key: &'static str,
    previous: Option<OsString>,
}

impl ProcessEnvGuard {
    /// Sets an environment variable and restores its previous value on drop.
    pub fn set(key: &'static str, value: impl AsRef<OsStr>) -> Self {
        let previous = std::env::var_os(key);
        // SAFETY: callers hold lock_process_env, so process environment mutation is serialized.
        unsafe { std::env::set_var(key, value) };
        Self { key, previous }
    }
}

impl Drop for ProcessEnvGuard {
    fn drop(&mut self) {
        match self.previous.take() {
            // SAFETY: the guard restores a serialized process environment mutation.
            Some(value) => unsafe { std::env::set_var(self.key, value) },
            // SAFETY: the guard clears a serialized process environment mutation.
            None => unsafe { std::env::remove_var(self.key) },
        }
    }
}

/// One worker input observed by tests, with timing and path boundaries in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SculptWorkerInput {
    /// A ray sample handed to the worker.
    Ray {
        /// Brush mode for the sample.
        mode: BrushMode,
        /// Whether the sample is a held pointer.
        hold: bool,
        /// Whether the skirt is preserved.
        preserve_skirt: bool,
        /// Milliseconds since the previous dispatch.
        elapsed_ms: f64,
    },
    /// A pointer path break.
    BreakPath,
    /// A stroke finish marker.
    Finish,
}
