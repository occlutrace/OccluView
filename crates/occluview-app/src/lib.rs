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

// Startup and shared document services.
mod bootstrap;
mod files;
pub mod invalidation;
mod layer_actions;
mod live_viewport;
mod repair_report;
mod scene_loading;
mod settings;
mod startup;

// Interface surfaces and shared presentation.
mod app;
mod i18n;
mod layers_overlay;
mod ui;
mod viewer;

// Editing tools.
mod align;
mod bridge_split;
mod bridge_split_overlay;
mod contact;
mod cut;
mod edit_mode;
mod measure;
mod mesh_editor;
mod sculpt;

// Platform integration.
mod desktop;

#[cfg(test)]
pub(crate) mod test_support;

pub use bootstrap::main_entry;

pub(crate) use startup::{StartupArgs, file_extensions, parse_args};

/// Windows AppUserModelID for the process, jump list, and installer shortcut.
#[cfg(windows)]
const APP_USER_MODEL_ID: &str = "OccluTrace.OccluView";

/// Linux desktop application id passed to the viewport builder.
#[cfg(target_os = "linux")]
const LINUX_DESKTOP_APP_ID: &str = "ai.occlutrace.OccluView";

#[cfg(test)]
mod dev;

#[cfg(test)]
mod primary_ui_tests;
