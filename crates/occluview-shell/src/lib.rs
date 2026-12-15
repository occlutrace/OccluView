//! Explorer integration for OccluView: a thumbnail provider, a preview handler and shell self-registration.
//!
//! `unsafe_code` is denied outside tests; the COM, registration and diagnostic-log modules re-enable it.
#![cfg_attr(not(test), deny(unsafe_code))]
#![cfg_attr(test, allow(clippy::expect_used, clippy::panic))]

#[cfg(any(windows, test))]
mod deferred_source;

pub mod error;

mod offscreen_factory;

#[cfg(any(windows, test))]
mod preview_canvas;

#[cfg(any(windows, test))]
mod preview_menu;

#[cfg(any(windows, test))]
mod preview_scene;

mod shell_contract;

#[cfg(any(test, all(windows, feature = "diagnostic-logs")))]
mod shell_diagnostics;

#[cfg(windows)]
pub mod com;

#[cfg(windows)]
pub mod registration;

pub use error::ShellError;

pub use shell_contract::{
    owns_extension, APP_EXE_NAME, DEDICATED_FILE_ICON_EXTENSIONS, OFFERED_ONLY_EXTENSIONS,
    PREVIEW_HANDLER_CATEGORY, SUPPORTED_EXTENSIONS, THUMBNAIL_PROVIDER_CATEGORY,
};

#[cfg(windows)]
pub use registration::notify_shell_associations_changed;

/// Do nothing on non-Windows builds, which lack a shell association store.
#[cfg(not(windows))]
pub fn notify_shell_associations_changed() {}
