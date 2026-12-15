//! Desktop viewer library behind the `occluview` binary; `main.rs` is the platform
//! shim that calls [`main_entry`].

// Test setup failures must fail the test instead of passing through an early return.
#![cfg_attr(test, allow(clippy::panic))]
// Platform FFI code opts in with its own `allow(unsafe_code)` attribute.
#![deny(unsafe_code)]

mod align;
pub(crate) mod app;
mod app_bootstrap;
mod app_files;
mod app_settings;
mod bridge_split;
mod bridge_split_overlay;
mod contact;
mod cut;
mod desktop;
mod edit_mode;
pub(crate) mod i18n;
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

pub use app_bootstrap::main_entry;
pub use startup::{
    file_extensions, parse_args, parse_args_from, should_append_incoming_open_state, StartupArgs,
};

/// Windows AppUserModelID for the process, jump list, and installer shortcut.
#[cfg(windows)]
pub(crate) const APP_USER_MODEL_ID: &str = "OccluTrace.OccluView";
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
