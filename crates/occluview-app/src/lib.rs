//! Desktop viewer library behind the `occluview` binary; `main.rs` is the platform
//! shim that calls [`main_entry`].

// Platform FFI code opts in with its own `allow(unsafe_code)` attribute.
#![deny(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::float_cmp,
        reason = "Tests compare exact floating-point fixtures and rendered values."
    )
)]

mod align;

mod app;

mod app_bootstrap;

mod app_files;

mod app_settings;

mod bridge_split;

mod bridge_split_overlay;

mod contact;

mod cut;

mod desktop;

mod edit_mode;

mod i18n;

pub mod invalidation;

mod layer_actions;

mod layers_overlay;

mod live_viewport;

mod measure;

mod mesh_editor;

mod repair_report;

mod scene_loading;

mod sculpt;

mod startup;

mod ui;

mod viewer;

#[cfg(test)]
pub(crate) mod test_support {
    use std::ffi::{OsStr, OsString};
    use std::sync::{Mutex, MutexGuard, Once};

    static TRACING_DISPATCH_LOCK: Mutex<()> = Mutex::new(());
    static TRACING_GLOBAL: Once = Once::new();
    static PROCESS_ENV_LOCK: Mutex<()> = Mutex::new(());

    /// Serialize tests that install a thread-local tracing subscriber because
    /// subscriber registration rebuilds the process-wide callsite interest cache.
    pub(crate) fn lock_tracing_dispatch() -> MutexGuard<'static, ()> {
        TRACING_GLOBAL.call_once(|| {
            // A global no-op subscriber keeps lazily registered callsites enabled
            // when another test thread registers one during a scoped subscriber.
            let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry());
        });
        TRACING_DISPATCH_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Serialize tests that temporarily mutate process environment variables.
    pub(crate) fn lock_process_env() -> MutexGuard<'static, ()> {
        PROCESS_ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Restores a process environment variable when dropped.
    pub(crate) struct ProcessEnvGuard {
        key: &'static str,
        previous: Option<OsString>,
    }

    impl ProcessEnvGuard {
        pub(crate) fn set(key: &'static str, value: impl AsRef<OsStr>) -> Self {
            let previous = std::env::var_os(key);
            std::env::set_var(key, value);
            Self { key, previous }
        }
    }

    impl Drop for ProcessEnvGuard {
        fn drop(&mut self) {
            match self.previous.take() {
                Some(value) => std::env::set_var(self.key, value),
                None => std::env::remove_var(self.key),
            }
        }
    }
}

pub use app_bootstrap::main_entry;

pub(crate) use startup::{file_extensions, parse_args, StartupArgs};

/// Windows AppUserModelID for the process, jump list, and installer shortcut.
#[cfg(windows)]
const APP_USER_MODEL_ID: &str = "OccluTrace.OccluView";

/// Linux desktop application id passed to the viewport builder.
#[cfg(target_os = "linux")]
const LINUX_DESKTOP_APP_ID: &str = "ai.occlutrace.OccluView";

#[cfg(test)]
mod panel_shots;

#[cfg(test)]
mod perf_harness;

#[cfg(test)]
mod primary_ui_tests;

#[cfg(test)]
mod wireframes;
