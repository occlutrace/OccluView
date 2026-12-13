//! `occluview-shell` -- Windows COM shell extension for OccluView.
//!
//! One in-process COM DLL with a thumbnail provider and a preview handler; the
//! preview CLSID is registered with the Windows Prevhost AppID. Both render
//! through [`occluview_render`].
#![cfg_attr(not(test), deny(unsafe_code))]
#![cfg_attr(test, allow(clippy::expect_used, clippy::panic))]
// deny rather than forbid: the Windows COM module relaxes unsafe_code for FFI.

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
#[cfg(test)]
mod shell_contract_tests;
#[cfg(any(test, all(windows, feature = "diagnostic-logs")))]
mod shell_diagnostics;
#[cfg(any(windows, test))]
mod stream_read {
    #[allow(unused_imports)]
    pub(crate) use occluview_thumbnail::stream_read::{
        read_capped_stream, read_capped_stream_until, StreamRead, StreamReadBounds,
    };
}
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

/// No-op shell refresh stub on non-Windows hosts.
#[cfg(not(windows))]
pub fn notify_shell_associations_changed() {}
