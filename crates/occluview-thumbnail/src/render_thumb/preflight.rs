use std::path::Path;

use occluview_formats::{FormatError, FormatKind};

use crate::thumbnail_format::infer_thumbnail_format;
use crate::ThumbnailError;

use super::cache::{self, ThumbnailFileCacheKey, ThumbnailFileMetadata, ThumbnailStreamCacheKey};
use super::limits::{MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES};

#[derive(Debug)]
pub(in crate::render_thumb) struct FileThumbnailRenderPlan {
    pub(in crate::render_thumb) metadata: ThumbnailFileMetadata,
    pub(in crate::render_thumb) cache_key: ThumbnailFileCacheKey,
}

/// Why a path cannot be rendered.
#[derive(Debug)]
pub(in crate::render_thumb) enum FileThumbnailPreflightError {
    UnsupportedExtension,
    Metadata(ThumbnailError),
    /// A directory, pipe, or device; opening a pipe blocks forever.
    NotAFile,
    Oversize {
        byte_len: usize,
    },
}

#[derive(Debug)]
pub(in crate::render_thumb) struct StreamThumbnailRenderPlan {
    pub(in crate::render_thumb) kind: FormatKind,
    pub(in crate::render_thumb) cache_key: ThumbnailStreamCacheKey,
}

/// Why a stream cannot be rendered.
#[derive(Debug)]
pub(in crate::render_thumb) enum StreamThumbnailPreflightError {
    Oversize { byte_len: usize },
    Format(FormatError),
}

/// Whether `path`'s extension is in [`crate::SUPPORTED_EXTENSIONS`], ASCII case-insensitively.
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

/// Gate a file: supported extension, regular file, at most `MAX_THUMBNAIL_FILE_BYTES`;
/// the cache key comes from the snapshot.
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

/// Gate stream bytes at `MAX_THUMBNAIL_INPUT_BYTES` before format inference.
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
