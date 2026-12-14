use std::path::Path;

use occluview_formats::{FormatError, FormatKind};

use crate::thumbnail_format::infer_thumbnail_format;
use crate::ThumbnailError;

use super::cache::{self, ThumbnailFileCacheKey, ThumbnailFileMetadata, ThumbnailStreamCacheKey};
use super::{MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES};

/// Preflight result for a path: the metadata snapshot and the cache key derived from it.
#[derive(Debug)]
pub(in crate::render_thumb) struct FileThumbnailRenderPlan {
    pub(in crate::render_thumb) metadata: ThumbnailFileMetadata,
    pub(in crate::render_thumb) cache_key: ThumbnailFileCacheKey,
}

/// Why a path cannot be rendered.
#[derive(Debug)]
pub(in crate::render_thumb) enum FileThumbnailPreflightError {
    /// Extension is not a format this build opens.
    UnsupportedExtension,
    /// The stat call failed and wrapped its error.
    Metadata(ThumbnailError),
    /// A directory, pipe, or device; opening a pipe blocks forever.
    NotAFile,
    /// Length is above the file cap.
    Oversize {
        byte_len: usize,
    },
}

/// Preflight result for a stream: the detected kind and the content key.
#[derive(Debug)]
pub(in crate::render_thumb) struct StreamThumbnailRenderPlan {
    pub(in crate::render_thumb) kind: FormatKind,
    pub(in crate::render_thumb) cache_key: ThumbnailStreamCacheKey,
}

/// Why a stream cannot be rendered.
#[derive(Debug)]
pub(in crate::render_thumb) enum StreamThumbnailPreflightError {
    /// Length is above the input cap.
    Oversize { byte_len: usize },
    /// Format inference failed.
    Format(FormatError),
}

/// True when `path`'s extension, compared ASCII case-insensitively, is in
/// [`crate::SUPPORTED_EXTENSIONS`].
pub(in crate::render_thumb) fn path_has_supported_thumbnail_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.trim_start_matches('.').to_ascii_lowercase())
        .is_some_and(|extension| {
            crate::SUPPORTED_EXTENSIONS
                .iter()
                .any(|supported| extension == *supported)
        })
}

/// Gate a file for the worker: registered extension, regular file, and at most
/// `MAX_THUMBNAIL_FILE_BYTES` (the cap itself is accepted); keys come from the snapshot.
pub(in crate::render_thumb) fn prepare_file_thumbnail_render(
    path: &Path,
) -> Result<FileThumbnailRenderPlan, FileThumbnailPreflightError> {
    if !path_has_supported_thumbnail_extension(path) {
        return Err(FileThumbnailPreflightError::UnsupportedExtension);
    }

    let (metadata, is_regular_file) = cache::thumbnail_file_metadata_and_regular(path)
        .map_err(FileThumbnailPreflightError::Metadata)?;
    if !is_regular_file {
        return Err(FileThumbnailPreflightError::NotAFile);
    }
    if metadata.byte_len > MAX_THUMBNAIL_FILE_BYTES as u64 {
        return Err(FileThumbnailPreflightError::Oversize {
            byte_len: usize::try_from(metadata.byte_len).unwrap_or(usize::MAX),
        });
    }

    Ok(FileThumbnailRenderPlan {
        metadata,
        cache_key: cache::ThumbnailFileCacheKey::new(path, &metadata),
    })
}

/// Gate stream bytes: at most `MAX_THUMBNAIL_INPUT_BYTES` before format inference; an
/// inference failure is a deterministic `Format` verdict.
pub(in crate::render_thumb) fn prepare_stream_thumbnail_render(
    extension: Option<&str>,
    bytes: &[u8],
) -> Result<StreamThumbnailRenderPlan, StreamThumbnailPreflightError> {
    if bytes.len() > MAX_THUMBNAIL_INPUT_BYTES {
        return Err(StreamThumbnailPreflightError::Oversize {
            byte_len: bytes.len(),
        });
    }
    let kind =
        infer_thumbnail_format(extension, bytes).map_err(StreamThumbnailPreflightError::Format)?;

    Ok(StreamThumbnailRenderPlan {
        kind,
        cache_key: cache::ThumbnailStreamCacheKey::new(kind, bytes),
    })
}
