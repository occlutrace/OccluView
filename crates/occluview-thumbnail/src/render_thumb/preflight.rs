use std::path::Path;

use crate::thumbnail_format::infer_thumbnail_format;

use super::cache;
use super::{
    FileThumbnailPreflightError, MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES,
    StreamThumbnailPreflightError,
};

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

pub(in crate::render_thumb) fn prepare_file_thumbnail_render(
    path: &Path,
) -> Result<cache::FileThumbnailRenderPlan, FileThumbnailPreflightError> {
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

    Ok(cache::FileThumbnailRenderPlan {
        metadata,
        cache_key: cache::ThumbnailFileCacheKey::new(path, &metadata),
    })
}

pub(in crate::render_thumb) fn prepare_stream_thumbnail_render(
    extension: Option<&str>,
    bytes: &[u8],
) -> Result<cache::StreamThumbnailRenderPlan, StreamThumbnailPreflightError> {
    if bytes.len() > MAX_THUMBNAIL_INPUT_BYTES {
        return Err(StreamThumbnailPreflightError::Oversize {
            byte_len: bytes.len(),
        });
    }
    let kind =
        infer_thumbnail_format(extension, bytes).map_err(StreamThumbnailPreflightError::Format)?;

    Ok(cache::StreamThumbnailRenderPlan {
        kind,
        cache_key: cache::ThumbnailStreamCacheKey::new(kind, bytes),
    })
}
