//! Desktop viewer library behind the `occluview` binary; `main.rs` calls [`main_entry`].
#![doc = include_str!("../README.md")]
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
pub(crate) use app::ui;
mod app;
pub(crate) use occluview_tools::{
    align, bridge_split, contact, cut, desktop, layers_overlay, measure, mesh_editor, sculpt,
    viewer,
};
pub(crate) use occluview_ui::i18n;

// Editing tools.
mod bridge_split_overlay;
mod edit_mode;

#[cfg(test)]
pub(crate) mod test_support;

pub use bootstrap::main_entry;

pub(crate) use startup::{StartupArgs, file_extensions, parse_args};

/// Windows `AppUserModelID` for the process, jump list, and installer shortcut.
#[cfg(windows)]
pub(crate) use occluview_tools::APP_USER_MODEL_ID;

/// Linux desktop application id passed to the viewport builder.
#[cfg(target_os = "linux")]
const LINUX_DESKTOP_APP_ID: &str = "ai.occlutrace.OccluView";

#[cfg(test)]
#[path = "tests/dev/mod.rs"]
mod dev;

#[cfg(test)]
#[path = "tests/primary_ui_contract/mod.rs"]
mod primary_ui_contract;

#[cfg(test)]
#[path = "tests/tool_cross/mod.rs"]
mod tool_cross;
