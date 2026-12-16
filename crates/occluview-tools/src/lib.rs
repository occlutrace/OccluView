//! Workspace-private tool controllers and presentation helpers for the desktop app.
#![doc = include_str!("../README.md")]
#![deny(unsafe_code)]
#![allow(
    missing_docs,
    reason = "Internal presentation and tool controllers consumed by occluview-app; API docs stay at the app boundary."
)]
#![cfg_attr(
    test,
    allow(
        clippy::float_cmp,
        reason = "Tests compare exact floating-point fixtures and rendered values."
    )
)]

pub mod align;
pub mod bridge_split;
pub mod contact;
pub mod cut;
pub mod desktop;
pub mod ids;
pub mod layer_actions;
pub mod layers_overlay;
pub mod measure;
pub mod mesh_editor;
pub mod sculpt;
pub mod viewer;

pub use occluview_ui::{i18n, settings, ui};

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

/// Ceiling for the 2D texture side requested from a device; also the layout
/// fallback when no device handle is available.
pub const MAX_RENDER_TEXTURE_DIMENSION: u32 = 8192;

/// Windows `AppUserModelID` for the process, jump list, and installer shortcut.
pub const APP_USER_MODEL_ID: &str = "OccluTrace.OccluView";
