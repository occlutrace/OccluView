//! Platform-neutral thumbnail pipeline for OccluView.
//!
//! Callers use four families of entry points: the `render_thumbnail*` functions render
//! RGBA8 from a path or a borrowed stream, the `render_thumbnail*_or_placeholder`
//! functions return a CPU-drawn placeholder when rendering fails, the
//! `try_render_thumbnail_*` functions return a [`ThumbnailAttempt`] so retryable
//! failures stay separate from placeholder pixels, and [`placeholder_thumbnail`]
//! draws that placeholder directly.
//!
//! Inputs are read through `occluview-formats`. Files at or below
//! [`fidelity::THUMBNAIL_FULL_FIDELITY_FILE_BYTES`] prefer the canonical readers, larger
//! ones prefer the decimating readers in [`fast_thumb`]. Pixel lookups use the file
//! metadata, the file content hash, and the stream content hash; OBJ and PLY file renders
//! skip the pixel caches because a companion material or image can change without the mesh.
//! Inputs above [`render_thumb::MAX_THUMBNAIL_INPUT_BYTES`] in memory or
//! [`render_thumb::MAX_THUMBNAIL_FILE_BYTES`] on disk are rejected before parsing.

#![deny(unsafe_code)]
#![cfg_attr(test, allow(clippy::expect_used, clippy::panic))]

pub mod error;
pub mod fast_thumb;
pub mod fidelity;
mod offscreen_factory;
pub mod placeholder;
pub mod render_thumb;
pub mod stream_read;
pub mod thumbnail_format;

pub use error::ThumbnailError;
pub use occluview_formats::V1_OPEN_EXTENSIONS as SUPPORTED_EXTENSIONS;
pub use occluview_render::ThumbnailSpec;
pub use placeholder::{placeholder_thumbnail, placeholder_thumbnail_kind, PlaceholderKind};
pub use render_thumb::{
    render_thumbnail, render_thumbnail_bytes, render_thumbnail_file,
    render_thumbnail_file_or_placeholder, render_thumbnail_file_or_placeholder_with_timeout,
    render_thumbnail_or_placeholder, render_thumbnail_or_placeholder_with_timeout,
    try_render_thumbnail_file, try_render_thumbnail_shared, ThumbnailAttempt,
};
