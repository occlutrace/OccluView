//! Platform-neutral thumbnail pipeline: render RGBA8 from a path or a borrowed
//! stream, with placeholder and retryable-attempt variants.
//!
//! Inputs are read through `occluview-formats`; pixel lookups use the file metadata,
//! content hashes and the stream hash. Inputs above the memory or file caps are
//! rejected before parsing.

#![deny(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        clippy::panic,
        clippy::float_cmp,
        reason = "thumbnail tests assert pixel fixtures with explicit comparisons and expectations"
    )
)]

pub mod error;
pub mod fast_thumb;
pub mod fidelity;
mod offscreen_factory;
pub mod placeholder;
pub mod render_thumb;
mod robust_range;
pub mod stream_read;
pub mod thumbnail_format;

pub use error::ThumbnailError;
pub use occluview_formats::V1_OPEN_EXTENSIONS as SUPPORTED_EXTENSIONS;
pub use occluview_render::ThumbnailSpec;
pub use placeholder::{PlaceholderKind, placeholder_thumbnail, placeholder_thumbnail_kind};
pub use render_thumb::{
    ThumbnailAttempt, render_thumbnail, render_thumbnail_bytes, render_thumbnail_file,
    render_thumbnail_file_or_placeholder, render_thumbnail_file_or_placeholder_with_timeout,
    render_thumbnail_or_placeholder, render_thumbnail_or_placeholder_with_timeout,
    try_render_thumbnail_file, try_render_thumbnail_shared,
};
