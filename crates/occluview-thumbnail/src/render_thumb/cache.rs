//! Thumbnail pixel caches shared by the render pipeline.
//! `keys` owns the path, content-hash, and stream keys and the LRU map; `metadata` reads the
//! size and modification time that a path key holds. Eviction is by key count and packed RGBA
//! pixel bytes.

mod keys;
mod metadata;

#[cfg(test)]
pub(super) use keys::LARGE_CONTENT_FIXTURE_BYTES;
pub(super) use keys::{
    ThumbnailFileCache, ThumbnailFileCacheKey, ThumbnailFileContentCache, ThumbnailFileContentKey,
    ThumbnailRequestKey, ThumbnailStreamCache, ThumbnailStreamCacheKey, thumbnail_background_key,
    thumbnail_file_cache, thumbnail_file_content_cache, thumbnail_file_content_key,
    thumbnail_stream_cache,
};
pub(super) use metadata::{
    FileThumbnailPreflightError, FileThumbnailRenderPlan, StreamThumbnailPreflightError,
    StreamThumbnailRenderPlan, ThumbnailFileMetadata, input_too_large_error, file_too_large_error,
    thumbnail_file_changed_since, thumbnail_file_metadata, thumbnail_file_metadata_and_regular,
    thumbnail_file_metadata_from_std,
};
