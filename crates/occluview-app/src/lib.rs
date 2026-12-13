//! `occluview-app`: the desktop viewer library behind the `occluview` binary.
//! `main.rs` holds only platform attributes and calls [`main_entry`]; the
//! module graph, startup order, single-instance handoff and panic boundary
//! live here, so composition is testable without parsing the binary source.
//!
//! Opens the files named on the CLI through `occluview-formats` and draws the
//! scene through the shared `occluview-render` wgpu pipeline. The viewport
//! uses a live eframe/wgpu callback when available; the offscreen path stays
//! for thumbnails, cut-view previews and fallback.
//!
//! Native desktop app for Windows and Linux. `app` and `viewer` hold the
//! application state and viewport; `scene_loading`, `align`, `edit_mode`,
//! `sculpt`, `cut` and `measure` change or inspect the model; `layer_*`,
//! `mesh_editor` and `ui` drive the panels and chrome; `desktop` owns the
//! single-instance handoff, shell surfaces, recent files and update notice.

// Test setup failures must fail the test instead of passing through an early return.
#![cfg_attr(test, allow(clippy::panic))]
// Platform FFI modules opt in with their own `#![allow(unsafe_code)]`; the rest
// of the crate stays unsafe-free.
#![deny(unsafe_code)]

pub mod invalidation;
mod startup;

pub use startup::{
    file_extensions, parse_args, parse_args_from, should_append_incoming_open_state, StartupArgs,
};

use anyhow::{Context, Result};
use std::path::PathBuf;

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
mod layer_actions;
mod layers_overlay;
mod live_viewport;
mod measure;
mod mesh_editor;
mod repair_report;
mod scene_loading;
mod sculpt;
mod ui;
mod viewer;

pub use app_bootstrap::main_entry;

#[cfg(windows)]
pub(crate) const APP_USER_MODEL_ID: &str = "OccluTrace.OccluView";
#[cfg(target_os = "linux")]
const LINUX_DESKTOP_APP_ID: &str = "ai.occlutrace.OccluView";

#[cfg(test)]
mod panel_shots;
#[cfg(test)]
mod perf_harness;
#[cfg(test)]
mod primary_ui_tests;
