//! Explorer integration for OccluView: a thumbnail provider and a preview handler.
//!
//! Explorer loads the DLL as a COM server. The thumbnail provider renders one
//! square RGBA frame for a file or stream; the preview handler draws the scene
//! into a child window with orbit, pan, zoom, fit and wireframe.
//!
//! `shell_contract` lists the registered extensions and shell category CLSIDs;
//! `registration` writes and removes the CLSIDs, `ProgID` entries and file
//! associations. Format dispatch, camera control and offscreen rendering also
//! build on non-Windows targets, where the tests run without COM.
//!
//! `unsafe_code` is denied outside tests, not forbidden, so the COM and
//! registration modules can re-enable it for Win32 calls.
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
