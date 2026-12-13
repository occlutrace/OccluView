use super::loading::{
    load_thumbnail_mesh_from_file, load_thumbnail_mesh_from_opened_file,
    thumbnail_format_kind_from_file_bytes,
};
use super::preflight::prepare_file_thumbnail_render;
use super::outcome::{thumbnail_attempt_for_file_worker_outcome, thumbnail_attempt_for_job_outcome};
use super::fallback::placeholder_for_oversize_input;
use super::{
    DEFAULT_THUMBNAIL_TIMEOUT, FileThumbnailPreflightError, MAX_THUMBNAIL_FILE_BYTES,
    ThumbnailAttempt, ThumbnailFileCacheKey, ThumbnailFileContentKey, ThumbnailFileMetadata,
    ThumbnailJobOutcome, ThumbnailJobProgress, ThumbnailRenderRequest, ThumbnailRequestKey, cache,
    render_coalesced_thumbnail_by, rendering, thumbnail_background_key, thumbnail_file_cache,
    thumbnail_file_content_cache, thumbnail_file_content_key, run_thumbnail_job_by_deadline,
};
#[cfg(test)]
use super::notify_thumbnail_file_cache_changed;
use crate::placeholder::placeholder_thumbnail;
use crate::ThumbnailError;
use occluview_formats::FormatError;
use occluview_render::{RenderDeadline, ThumbnailSpec};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Load a local file through the shared reader and render a thumbnail.
///
/// The filename supplies the extension hint that selects the container parser
/// for formats without a unique signature. This path is preferred for Explorer
/// `IInitializeWithFile` / `IInitializeWithItem` initialization.
///
/// # Errors
/// Returns [`ThumbnailError::Format`] for unsupported/malformed inputs and
/// [`ThumbnailError::Render`] for GPU/offscreen failures.
pub fn render_thumbnail_file(path: &Path, spec: ThumbnailSpec) -> Result<Vec<u8>, ThumbnailError> {
    let metadata = cache::thumbnail_file_metadata(path)?;
    let mesh = load_thumbnail_mesh_from_file(path, metadata)?;
    rendering::render_mesh_thumbnail(mesh, spec, RenderDeadline::after(DEFAULT_THUMBNAIL_TIMEOUT))
}

/// Render a local file thumbnail or return the deterministic fallback
/// placeholder.
#[must_use]
pub fn render_thumbnail_file_or_placeholder(path: &Path, spec: ThumbnailSpec) -> Vec<u8> {
    render_thumbnail_file_or_placeholder_with_timeout(path, spec, DEFAULT_THUMBNAIL_TIMEOUT)
}

/// Render a local file with a bounded wait or return the deterministic
/// placeholder.
#[must_use]
pub fn render_thumbnail_file_or_placeholder_with_timeout(
    path: &Path,
    spec: ThumbnailSpec,
    timeout: Duration,
) -> Vec<u8> {
    try_render_thumbnail_file(path, spec, timeout).into_pixels_or_placeholder(spec)
}

/// Render a local file with a bounded wait, reporting transient failures
/// instead of masking them as placeholder pixels.
///
/// Use this when the caller is Explorer's thumbnail cache; see
/// [`ThumbnailAttempt`].
#[must_use]
pub fn try_render_thumbnail_file(
    path: &Path,
    spec: ThumbnailSpec,
    timeout: Duration,
) -> ThumbnailAttempt {
    try_render_thumbnail_file_with_request(path, spec, ThumbnailRenderRequest::new(timeout))
}

/// Render a local file for a Shell request whose deadline starts at entry.
#[must_use]
pub fn try_render_thumbnail_file_with_request(
    path: &Path,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
) -> ThumbnailAttempt {
    if Instant::now() >= request.response_deadline() {
        return ThumbnailAttempt::TransientFailure;
    }

    // Extension support is a deterministic path check; keep it outside the
    // worker so unrelated files do not consume a lane.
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
    thumbnail_attempt_for_file_worker_outcome(outcome, spec, request)
}

fn path_has_supported_thumbnail_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|extension| {
            crate::SUPPORTED_EXTENSIONS
                .iter()
                .any(|supported| extension == *supported)
        })
}

fn render_file_thumbnail_worker(
    path: PathBuf,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
    progress: std::sync::mpsc::SyncSender<ThumbnailJobProgress<ThumbnailAttempt>>,
) {
    let plan = match prepare_file_thumbnail_render(&path) {
        Ok(plan) => plan,
        Err(FileThumbnailPreflightError::UnsupportedExtension) => {
            let _ = progress.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
                placeholder_thumbnail(spec),
            )));
            return;
        }
        Err(FileThumbnailPreflightError::Metadata(error)) => {
            // Sharing violations and vanished files are transient, not verdicts.
            tracing::warn!(?error, extension = ?path.extension(), "thumbnail file metadata failed");
            let _ = progress.send(ThumbnailJobProgress::Finished(
                ThumbnailAttempt::TransientFailure,
            ));
            return;
        }
        Err(FileThumbnailPreflightError::NotAFile) => {
            // A directory or pipe does not become a scan on retry. Opening a
            // pipe with no writer would block the bounded worker.
            tracing::warn!(
                extension = ?path.extension(),
                "thumbnail path is not a regular file; returning placeholder"
            );
            let _ = progress.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
                placeholder_thumbnail(spec),
            )));
            return;
        }
        Err(FileThumbnailPreflightError::Oversize { byte_len }) => {
            let _ = progress.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
                placeholder_for_oversize_input(spec, byte_len),
            )));
            return;
        }
    };

    let source = match occluview_formats::dispatch::read_opened_file_bytes_with_limit(
        &path,
        MAX_THUMBNAIL_FILE_BYTES as u64,
    ) {
        Ok(source) => source,
        Err(FormatError::TooLarge { bytes, .. }) => {
            let byte_len = usize::try_from(bytes).unwrap_or(usize::MAX);
            let _ = progress.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
                placeholder_for_oversize_input(spec, byte_len),
            )));
            return;
        }
        Err(error) => {
            tracing::warn!(?error, extension = ?path.extension(), "thumbnail file read failed");
            let _ = progress.send(ThumbnailJobProgress::Finished(
                ThumbnailAttempt::TransientFailure,
            ));
            return;
        }
    };

    let opened_metadata = cache::thumbnail_file_metadata_from_std(source.initial_metadata());
    if !source.initial_metadata().is_file()
        || opened_metadata != plan.metadata
        || u64::try_from(source.file_bytes().as_slice().len()).unwrap_or(u64::MAX)
            != plan.metadata.byte_len
    {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed between preflight and bounded read"
        );
        let _ = progress.send(ThumbnailJobProgress::Finished(
            ThumbnailAttempt::TransientFailure,
        ));
        return;
    }

    let kind = match thumbnail_format_kind_from_file_bytes(source.file_bytes()) {
        Ok(kind) => kind,
        Err(error) => {
            let attempt = thumbnail_attempt_for_job_outcome(
                ThumbnailJobOutcome::Finished(Err(error)),
                spec,
                request.response_timeout(),
                "file",
            );
            let _ = progress.send(ThumbnailJobProgress::Finished(attempt));
            return;
        }
    };
    let cacheable_by_primary_bytes = file_thumbnail_can_share_primary_bytes(kind);
    let content_key = cacheable_by_primary_bytes
        .then(|| thumbnail_file_content_key(&path, source.file_bytes().as_slice()));

    // The preflight was path based. Re-check the held source and the path
    // before a cache hit can answer.
    if !thumbnail_file_source_matches(&path, &source, &plan.metadata) {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed during content preparation"
        );
        let _ = progress.send(ThumbnailJobProgress::Finished(
            ThumbnailAttempt::TransientFailure,
        ));
        return;
    }

    if let Some(content_key) = content_key.as_ref() {
        if let Some(pixels) = file_content_cache_lookup(content_key, spec) {
            if !thumbnail_file_source_matches(&path, &source, &plan.metadata) {
                let _ = progress.send(ThumbnailJobProgress::Finished(
                    ThumbnailAttempt::TransientFailure,
                ));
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
            let _ = progress.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
                pixels,
            )));
            return;
        }
    }

    let cache_keys = if cacheable_by_primary_bytes {
        FileThumbnailCacheKeys {
            path: Some(plan.cache_key.clone()),
            content: content_key.clone(),
        }
    } else {
        FileThumbnailCacheKeys {
            path: None,
            content: None,
        }
    };
    let metadata = plan.metadata;
    if !cacheable_by_primary_bytes {
        let attempt = render_file_thumbnail_mesh_job(
            path,
            source,
            kind,
            metadata,
            cache_keys,
            spec,
            request,
            Some(progress.clone()),
        );
        let _ = progress.send(ThumbnailJobProgress::Finished(attempt));
        return;
    }
    let Some(content_key) = content_key else {
        let _ = progress.send(ThumbnailJobProgress::Finished(
            ThumbnailAttempt::TransientFailure,
        ));
        return;
    };
    let inflight_key = ThumbnailRequestKey::FileContent {
        cache_key: content_key,
        size_px: spec.size_px,
        background: thumbnail_background_key(spec.background),
    };
    let progress_for_render = progress.clone();
    let attempt =
        render_coalesced_thumbnail_by(inflight_key, request.response_deadline(), move || {
            render_file_thumbnail_mesh_job(
                path,
                source,
                kind,
                metadata,
                cache_keys,
                spec,
                request,
                Some(progress_for_render),
            )
        });
    let _ = progress.send(ThumbnailJobProgress::Finished(attempt));
}

pub(super) fn file_thumbnail_can_share_primary_bytes(
    kind: occluview_formats::FormatKind,
) -> bool {
    !matches!(
        kind,
        occluview_formats::FormatKind::Obj | occluview_formats::FormatKind::Ply
    )
}

fn thumbnail_file_source_matches(
    path: &Path,
    source: &occluview_formats::dispatch::OpenedFileBytes,
    expected: &ThumbnailFileMetadata,
) -> bool {
    // Freshness compares length and timestamp, not filesystem identity, so a
    // replacement can pass; the owned buffer keeps digest and parser input aligned.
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

pub(super) struct FileThumbnailCacheKeys {
    pub(super) path: Option<ThumbnailFileCacheKey>,
    pub(super) content: Option<ThumbnailFileContentKey>,
}

#[cfg(test)]
pub(super) fn render_file_thumbnail_job(
    path: PathBuf,
    metadata: ThumbnailFileMetadata,
    cache_keys: FileThumbnailCacheKeys,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
) -> ThumbnailAttempt {
    let source = match occluview_formats::dispatch::read_opened_file_bytes_with_limit(
        &path,
        MAX_THUMBNAIL_FILE_BYTES as u64,
    ) {
        Ok(source) => source,
        Err(error) => {
            return thumbnail_attempt_for_job_outcome(
                ThumbnailJobOutcome::Finished(Err(error.into())),
                spec,
                request.response_timeout(),
                "file",
            );
        }
    };
    if !source.initial_metadata().is_file()
        || cache::thumbnail_file_metadata_from_std(source.initial_metadata()) != metadata
    {
        return ThumbnailAttempt::TransientFailure;
    }
    let kind = match thumbnail_format_kind_from_file_bytes(source.file_bytes()) {
        Ok(kind) => kind,
        Err(error) => {
            return thumbnail_attempt_for_job_outcome(
                ThumbnailJobOutcome::Finished(Err(error)),
                spec,
                request.response_timeout(),
                "file",
            );
        }
    };
    render_file_thumbnail_mesh_job(
        path, source, kind, metadata, cache_keys, spec, request, None,
    )
}

fn render_file_thumbnail_mesh_job(
    path: PathBuf,
    source: occluview_formats::dispatch::OpenedFileBytes,
    kind: occluview_formats::FormatKind,
    metadata: ThumbnailFileMetadata,
    cache_keys: FileThumbnailCacheKeys,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
    progress: Option<std::sync::mpsc::SyncSender<ThumbnailJobProgress<ThumbnailAttempt>>>,
) -> ThumbnailAttempt {
    let may_warm_cache = cache_keys.path.is_some() || cache_keys.content.is_some();
    if !may_warm_cache && Instant::now() >= request.response_deadline() {
        return ThumbnailAttempt::TransientFailure;
    }
    if !thumbnail_file_source_matches(&path, &source, &metadata) {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed before parsing; reporting transient failure"
        );
        return ThumbnailAttempt::TransientFailure;
    }
    let mesh = match load_thumbnail_mesh_from_opened_file(&path, &source, kind) {
        Ok(mesh) => mesh,
        Err(error) => {
            if !thumbnail_file_source_matches(&path, &source, &metadata) {
                return ThumbnailAttempt::TransientFailure;
            }
            return thumbnail_attempt_for_job_outcome(
                ThumbnailJobOutcome::Finished(Err(error)),
                spec,
                request.response_timeout(),
                "file",
            );
        }
    };
    if !thumbnail_file_source_matches(&path, &source, &metadata) {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed during parsing; reporting transient failure"
        );
        return ThumbnailAttempt::TransientFailure;
    }
    if !may_warm_cache && Instant::now() >= request.response_deadline() {
        return ThumbnailAttempt::TransientFailure;
    }
    if let Some(progress) = &progress {
        let _ = progress.send(ThumbnailJobProgress::Prepared);
    }
    // Free the parser's snapshot up to the file cap before waiting on renderer
    // setup or GPU work.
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
    if cache::thumbnail_file_changed_since(&path, &metadata) {
        tracing::warn!(
            extension = ?path.extension(),
            "thumbnail source changed during rendering; reporting transient failure"
        );
        return ThumbnailAttempt::TransientFailure;
    }
    if let Ok(pixels) = &result {
        if cache_keys.path.is_some() || cache_keys.content.is_some() {
            cache_file_thumbnail(
                cache_keys.path,
                cache_keys.content,
                spec.size_px,
                thumbnail_background_key(spec.background),
                pixels,
            );
        }
    }
    thumbnail_attempt_for_job_outcome(
        ThumbnailJobOutcome::Finished(result),
        spec,
        request.response_timeout(),
        "file",
    )
}

fn cache_file_thumbnail(
    path_cache_key: Option<ThumbnailFileCacheKey>,
    content_cache_key: Option<ThumbnailFileContentKey>,
    size_px: u16,
    background: [u64; 4],
    pixels: &[u8],
) {
    if let Some(path_cache_key) = path_cache_key {
        if let Ok(mut cache) = thumbnail_file_cache().lock() {
            cache.insert_with_background(path_cache_key, size_px, background, pixels);
        }
    }
    if let Some(content_key) = content_cache_key {
        if let Ok(mut cache) = thumbnail_file_content_cache().lock() {
            cache.insert_with_background(content_key, size_px, background, pixels);
        }
    }
    #[cfg(test)]
    notify_thumbnail_file_cache_changed();
}
