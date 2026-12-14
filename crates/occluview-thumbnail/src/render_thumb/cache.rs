//! Thumbnail caches shared by the render pipeline.
//! `keys` derives the path, content-hash, and stream keys; `lru` stores pixels by
//! key and evicts by key count and packed RGBA bytes; `metadata` reads the file
//! snapshot behind a path key.

mod keys;
mod lru;
mod metadata;

#[cfg(test)]
pub(super) use keys::LARGE_CONTENT_FIXTURE_BYTES;
pub(super) use keys::{
    ThumbnailFileCacheKey, ThumbnailFileContentKey, ThumbnailRequestKey, ThumbnailStreamCacheKey,
    thumbnail_background_key, thumbnail_file_content_key,
};
pub(super) use lru::{
    ThumbnailFileCache, ThumbnailFileContentCache, ThumbnailStreamCache, thumbnail_file_cache,
    thumbnail_file_content_cache, thumbnail_stream_cache,
};
pub(super) use metadata::{
    ThumbnailFileMetadata, input_too_large_error, file_too_large_error,
    thumbnail_file_changed_since, thumbnail_file_metadata, thumbnail_file_metadata_and_regular,
    thumbnail_file_metadata_from_std,
};
