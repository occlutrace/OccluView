//! File-backed thumbnail rendering, streaming requests, and pixel cache sharing.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use occluview_formats::dispatch::{OpenedFileBytes, read_opened_file_bytes_with_limit};
use occluview_formats::{FormatError, FormatKind};
use occluview_render::{RenderDeadline, ThumbnailSpec};

use crate::ThumbnailError;
use crate::placeholder::placeholder_thumbnail;

use super::fallback::placeholder_for_oversize_file;
use super::loading::{
    load_thumbnail_mesh_from_file, load_thumbnail_mesh_from_opened_file,
    thumbnail_format_kind_from_file_bytes,
};
use super::outcome::{thumbnail_attempt_for_job_result, thumbnail_attempt_for_worker_outcome};
use super::preflight::{
    FileThumbnailPreflightError, path_has_supported_thumbnail_extension,
    prepare_file_thumbnail_render,
};
use super::{
    DEFAULT_THUMBNAIL_TIMEOUT, MAX_THUMBNAIL_FILE_BYTES, ThumbnailAttempt, ThumbnailFileCacheKey,
    ThumbnailFileContentKey, ThumbnailFileMetadata, ThumbnailJobProgress, ThumbnailRenderRequest,
    ThumbnailRequestKey, cache, render_coalesced_thumbnail_by, rendering,
    run_thumbnail_job_by_deadline, thumbnail_background_key, thumbnail_file_cache,
    thumbnail_file_content_cache, thumbnail_file_content_key,
};

fn non_regular_file_error() -> ThumbnailError {
    ThumbnailError::Format(FormatError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "thumbnail path is not a regular file",
    )))
}

/// Load a regular local file and render a thumbnail, taking the extension from the path.
///
/// # Errors
/// Returns `Format` for bad input, `Render` for GPU failure, or `Io(InvalidInput)`
/// for a non-regular file.
pub fn render_thumbnail_file(path: &Path, spec: ThumbnailSpec) -> Result<Vec<u8>, ThumbnailError> {
    let (metadata, is_regular_file) = cache::thumbnail_file_metadata_and_regular(path)?;
    if !is_regular_file {
        return Err(non_regular_file_error());
    }
    let mesh = load_thumbnail_mesh_from_file(path, metadata)?;
    rendering::render_mesh_thumbnail(mesh, spec, RenderDeadline::after(DEFAULT_THUMBNAIL_TIMEOUT))
}

/// Render a local file thumbnail or return the fallback placeholder.
#[must_use]
pub fn render_thumbnail_file_or_placeholder(path: &Path, spec: ThumbnailSpec) -> Vec<u8> {
    render_thumbnail_file_or_placeholder_with_timeout(path, spec, DEFAULT_THUMBNAIL_TIMEOUT)
}

/// Render a local file with a bounded wait or return the fallback placeholder.
#[must_use]
pub fn render_thumbnail_file_or_placeholder_with_timeout(
    path: &Path,
    spec: ThumbnailSpec,
    timeout: Duration,
) -> Vec<u8> {
    try_render_thumbnail_file(path, spec, timeout).into_pixels_or_placeholder(spec)
}

/// Render a local file with a bounded wait, reporting transient failures instead
/// of placeholder pixels.
#[must_use]
pub fn try_render_thumbnail_file(
    path: &Path,
    spec: ThumbnailSpec,
    timeout: Duration,
) -> ThumbnailAttempt {
    try_render_thumbnail_file_with_request(path, spec, ThumbnailRenderRequest::new(timeout))
}

/// Render a local file with a prepared request deadline.
#[must_use]
pub fn try_render_thumbnail_file_with_request(
    path: &Path,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
) -> ThumbnailAttempt {
    if Instant::now() >= request.response_deadline() {
        return ThumbnailAttempt::TransientFailure;
    }

    // Keep the path check outside the worker so unrelated files take no lane.
    if !path_has_supported_thumbnail_extension(path) {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail file extension is not registered for OccluView; returning placeholder"
        );
        return ThumbnailAttempt::Bitmap(placeholder_thumbnail(spec));
    }

    let path = path.to_path_buf();
    let outcome = run_thumbnail_job_by_deadline(request.response_deadline(), move |progress| {
        render_file_thumbnail_worker(path, spec, request, progress);
    });
    thumbnail_attempt_for_worker_outcome(outcome, request, "file")
}

fn finish(
    progress: &std::sync::mpsc::SyncSender<ThumbnailJobProgress<ThumbnailAttempt>>,
    attempt: ThumbnailAttempt,
) {
    // Receiver gone after a timeout, the finish notification is best-effort.
    drop(progress.send(ThumbnailJobProgress::Finished(attempt)));
}

fn preflight_failure_attempt(
    error: FileThumbnailPreflightError,
    path: &Path,
    spec: ThumbnailSpec,
) -> ThumbnailAttempt {
    match error {
        FileThumbnailPreflightError::UnsupportedExtension => {
            ThumbnailAttempt::Bitmap(placeholder_thumbnail(spec))
        }
        FileThumbnailPreflightError::Metadata(error) => {
            tracing::warn!(?error, extension = ?path.extension(), "thumbnail file metadata failed");
            ThumbnailAttempt::TransientFailure
        }
        FileThumbnailPreflightError::NotAFile => {
            tracing::warn!(
                extension = ?path.extension(),
                "thumbnail path is not a regular file; returning placeholder"
            );
            ThumbnailAttempt::Bitmap(placeholder_thumbnail(spec))
        }
        FileThumbnailPreflightError::Oversize { byte_len } => {
            ThumbnailAttempt::Bitmap(placeholder_for_oversize_file(spec, byte_len))
        }
    }
}

fn read_thumbnail_file_source(
    path: &Path,
    expected: &ThumbnailFileMetadata,
    spec: ThumbnailSpec,
) -> Result<OpenedFileBytes, ThumbnailAttempt> {
    let source = match read_opened_file_bytes_with_limit(path, MAX_THUMBNAIL_FILE_BYTES as u64) {
        Ok(source) => source,
        Err(FormatError::TooLarge { bytes, .. }) => {
            let byte_len = usize::try_from(bytes).unwrap_or(usize::MAX);
            return Err(ThumbnailAttempt::Bitmap(placeholder_for_oversize_file(
                spec, byte_len,
            )));
        }
        Err(error) => {
            tracing::warn!(?error, extension = ?path.extension(), "thumbnail file read failed");
            return Err(ThumbnailAttempt::TransientFailure);
        }
    };
    let opened_metadata = cache::thumbnail_file_metadata_from_std(source.initial_metadata());
    if !source.initial_metadata().is_file()
        || opened_metadata != *expected
        || u64::try_from(source.file_bytes().as_slice().len()).unwrap_or(u64::MAX)
            != expected.byte_len
    {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed between preflight and bounded read"
        );
        return Err(ThumbnailAttempt::TransientFailure);
    }
    Ok(source)
}

fn render_file_thumbnail_worker(
    path: PathBuf,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
    progress: std::sync::mpsc::SyncSender<ThumbnailJobProgress<ThumbnailAttempt>>,
) {
    let plan = match prepare_file_thumbnail_render(&path) {
        Ok(plan) => plan,
        Err(error) => {
            finish(&progress, preflight_failure_attempt(error, &path, spec));
            return;
        }
    };

    if let Some(pixels) = file_path_cache_lookup(&plan.cache_key, spec) {
        finish(&progress, ThumbnailAttempt::Bitmap(pixels));
        return;
    }

    let source = match read_thumbnail_file_source(&path, &plan.metadata, spec) {
        Ok(source) => source,
        Err(attempt) => {
            finish(&progress, attempt);
            return;
        }
    };

    let kind = match thumbnail_format_kind_from_file_bytes(source.file_bytes()) {
        Ok(kind) => kind,
        Err(error) => {
            let attempt = thumbnail_attempt_for_job_result(Err(error), spec, "file");
            finish(&progress, attempt);
            return;
        }
    };
    let cacheable_by_primary_bytes = file_thumbnail_can_share_primary_bytes(kind);
    let content_key = cacheable_by_primary_bytes
        .then(|| thumbnail_file_content_key(&path, source.file_bytes().as_slice()));

    // Re-check the held source and path before a cache hit can answer.
    if !thumbnail_file_source_matches(&path, &source, &plan.metadata) {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed during content preparation"
        );
        finish(&progress, ThumbnailAttempt::TransientFailure);
        return;
    }

    if let Some(content_key) = content_key.as_ref()
        && let Some(pixels) = file_content_cache_lookup(content_key, spec)
    {
        if !thumbnail_file_source_matches(&path, &source, &plan.metadata) {
            finish(&progress, ThumbnailAttempt::TransientFailure);
            return;
        }
        if let Ok(mut path_cache) = thumbnail_file_cache().lock() {
            path_cache.insert_with_background(
                plan.cache_key.clone(),
                spec.size_px,
                thumbnail_background_key(spec.background),
                &pixels,
            );
        }
        finish(&progress, ThumbnailAttempt::Bitmap(pixels));
        return;
    }

    let cache_keys = match content_key {
        Some(content_key) => FileThumbnailCacheKeys {
            path: Some(plan.cache_key),
            content: Some(content_key),
        },
        None => FileThumbnailCacheKeys {
            path: None,
            content: None,
        },
    };
    let attempt = render_or_join_file_thumbnail(
        ThumbnailFileSource {
            path,
            source,
            kind,
            metadata: plan.metadata,
        },
        cache_keys,
        spec,
        request,
        progress.clone(),
    );
    finish(&progress, attempt);
}

fn render_or_join_file_thumbnail(
    file: ThumbnailFileSource,
    cache_keys: FileThumbnailCacheKeys,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
    progress: std::sync::mpsc::SyncSender<ThumbnailJobProgress<ThumbnailAttempt>>,
) -> ThumbnailAttempt {
    let Some(content_key) = cache_keys.content.clone() else {
        return render_file_thumbnail_mesh_job(file, cache_keys, spec, request, Some(progress));
    };
    let inflight_key = ThumbnailRequestKey::FileContent {
        cache_key: content_key,
        size_px: spec.size_px,
        background: thumbnail_background_key(spec.background),
    };
    render_coalesced_thumbnail_by(inflight_key, request.response_deadline(), move || {
        render_file_thumbnail_mesh_job(file, cache_keys, spec, request, Some(progress))
    })
}

/// Whether the primary bytes alone identify the render; OBJ and PLY load sidecar
/// materials and skip the pixel caches.
pub(super) fn file_thumbnail_can_share_primary_bytes(kind: FormatKind) -> bool {
    !matches!(kind, FormatKind::Obj | FormatKind::Ply)
}

fn thumbnail_file_source_matches(
    path: &Path,
    source: &OpenedFileBytes,
    expected: &ThumbnailFileMetadata,
) -> bool {
    source
        .current_metadata()
        .ok()
        .filter(std::fs::Metadata::is_file)
        .is_some_and(|metadata| cache::thumbnail_file_metadata_from_std(&metadata) == *expected)
        && !cache::thumbnail_file_changed_since(path, expected)
}

fn file_content_cache_lookup(
    key: &ThumbnailFileContentKey,
    spec: ThumbnailSpec,
) -> Option<Vec<u8>> {
    thumbnail_file_content_cache()
        .lock()
        .ok()
        .and_then(|mut cache| {
            cache.get_with_background(key, spec.size_px, thumbnail_background_key(spec.background))
        })
}

fn file_path_cache_lookup(key: &ThumbnailFileCacheKey, spec: ThumbnailSpec) -> Option<Vec<u8>> {
    thumbnail_file_cache().lock().ok().and_then(|mut cache| {
        cache.get_with_background(key, spec.size_px, thumbnail_background_key(spec.background))
    })
}

pub(super) struct FileThumbnailCacheKeys {
    pub(super) path: Option<ThumbnailFileCacheKey>,
    pub(super) content: Option<ThumbnailFileContentKey>,
}

#[cfg(test)]
pub(super) fn render_file_thumbnail_worker_for_tests(
    path: PathBuf,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
    progress: std::sync::mpsc::SyncSender<ThumbnailJobProgress<ThumbnailAttempt>>,
) {
    render_file_thumbnail_worker(path, spec, request, progress);
}

#[cfg(test)]
pub(super) fn render_file_thumbnail_job(
    path: PathBuf,
    metadata: ThumbnailFileMetadata,
    cache_keys: FileThumbnailCacheKeys,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
) -> ThumbnailAttempt {
    let source = match read_thumbnail_file_source(&path, &metadata, spec) {
        Ok(source) => source,
        Err(attempt) => return attempt,
    };
    let kind = match thumbnail_format_kind_from_file_bytes(source.file_bytes()) {
        Ok(kind) => kind,
        Err(error) => {
            return thumbnail_attempt_for_job_result(Err(error), spec, "file");
        }
    };
    render_file_thumbnail_mesh_job(
        ThumbnailFileSource {
            path,
            source,
            kind,
            metadata,
        },
        cache_keys,
        spec,
        request,
        None,
    )
}

struct ThumbnailFileSource {
    path: PathBuf,
    source: OpenedFileBytes,
    kind: FormatKind,
    metadata: ThumbnailFileMetadata,
}

fn render_file_thumbnail_mesh_job(
    file: ThumbnailFileSource,
    cache_keys: FileThumbnailCacheKeys,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
    progress: Option<std::sync::mpsc::SyncSender<ThumbnailJobProgress<ThumbnailAttempt>>>,
) -> ThumbnailAttempt {
    let ThumbnailFileSource {
        path,
        source,
        kind,
        metadata,
    } = file;
    let may_warm_cache = cache_keys.path.is_some() || cache_keys.content.is_some();
    if let Some(attempt) =
        mesh_job_pre_parse_failure(&path, &source, &metadata, may_warm_cache, request)
    {
        return attempt;
    }
    let mesh = match load_thumbnail_mesh_from_opened_file(&path, &source, kind) {
        Ok(mesh) => mesh,
        Err(error) => {
            if !thumbnail_file_source_matches(&path, &source, &metadata) {
                return ThumbnailAttempt::TransientFailure;
            }
            return thumbnail_attempt_for_job_result(Err(error), spec, "file");
        }
    };
    if let Some(attempt) =
        mesh_job_post_parse_failure(&path, &source, &metadata, may_warm_cache, request)
    {
        return attempt;
    }
    if let Some(progress) = &progress {
        // Receiver may be gone, the prepared notification is best-effort.
        drop(progress.send(ThumbnailJobProgress::Prepared));
    }
    drop(source);
    let result = rendering::render_mesh_thumbnail_with_adapter_policy(
        mesh,
        spec,
        RenderDeadline::at(if may_warm_cache {
            request.cache_warm_deadline()
        } else {
            request.response_deadline()
        }),
        request.adapter_policy(),
    );
    finish_mesh_job(&path, &metadata, cache_keys, spec, result)
}

fn mesh_job_pre_parse_failure(
    path: &Path,
    source: &OpenedFileBytes,
    metadata: &ThumbnailFileMetadata,
    may_warm_cache: bool,
    request: ThumbnailRenderRequest,
) -> Option<ThumbnailAttempt> {
    if !may_warm_cache && Instant::now() >= request.response_deadline() {
        return Some(ThumbnailAttempt::TransientFailure);
    }
    if !thumbnail_file_source_matches(path, source, metadata) {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed before parsing; reporting transient failure"
        );
        return Some(ThumbnailAttempt::TransientFailure);
    }
    None
}

fn mesh_job_post_parse_failure(
    path: &Path,
    source: &OpenedFileBytes,
    metadata: &ThumbnailFileMetadata,
    may_warm_cache: bool,
    request: ThumbnailRenderRequest,
) -> Option<ThumbnailAttempt> {
    if !thumbnail_file_source_matches(path, source, metadata) {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed during parsing; reporting transient failure"
        );
        return Some(ThumbnailAttempt::TransientFailure);
    }
    if !may_warm_cache && Instant::now() >= request.response_deadline() {
        return Some(ThumbnailAttempt::TransientFailure);
    }
    None
}

fn finish_mesh_job(
    path: &Path,
    metadata: &ThumbnailFileMetadata,
    cache_keys: FileThumbnailCacheKeys,
    spec: ThumbnailSpec,
    result: Result<Vec<u8>, ThumbnailError>,
) -> ThumbnailAttempt {
    if cache::thumbnail_file_changed_since(path, metadata) {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed during rendering; reporting transient failure"
        );
        return ThumbnailAttempt::TransientFailure;
    }
    if let Ok(pixels) = &result
        && (cache_keys.path.is_some() || cache_keys.content.is_some())
    {
        cache_file_thumbnail(
            cache_keys.path,
            cache_keys.content,
            spec.size_px,
            thumbnail_background_key(spec.background),
            pixels,
        );
    }
    thumbnail_attempt_for_job_result(result, spec, "file")
}

fn cache_file_thumbnail(
    path_cache_key: Option<ThumbnailFileCacheKey>,
    content_cache_key: Option<ThumbnailFileContentKey>,
    size_px: u16,
    background: [u64; 4],
    pixels: &[u8],
) {
    if let Some(path_cache_key) = path_cache_key
        && let Ok(mut cache) = thumbnail_file_cache().lock()
    {
        cache.insert_with_background(path_cache_key, size_px, background, pixels);
    }
    if let Some(content_key) = content_cache_key
        && let Ok(mut cache) = thumbnail_file_content_cache().lock()
    {
        cache.insert_with_background(content_key, size_px, background, pixels);
    }
    #[cfg(test)]
    super::test_support::notify_thumbnail_file_cache_changed();
}
