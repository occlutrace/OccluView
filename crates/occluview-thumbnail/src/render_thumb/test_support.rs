use std::path::PathBuf;
use std::sync::MutexGuard;

use occluview_core::Mesh;
use occluview_render::{RenderDeadline, ThumbnailSpec};

use crate::ThumbnailError;

use super::cache::ThumbnailFileMetadata;
use super::file::{
    FileThumbnailCacheKeys, ThumbnailFileSource, read_thumbnail_file_source,
    render_file_thumbnail_mesh_job,
};
use super::loading::thumbnail_format_kind_from_file_bytes;
use super::outcome::thumbnail_attempt_for_job_result;
use super::{ThumbnailAttempt, ThumbnailRenderRequest};

pub(in crate::render_thumb) fn render_file_thumbnail_job(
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

/// Serializes tests that initialize the shared thumbnail offscreen renderer.
pub(in crate::render_thumb) fn acquire_render_guard() -> MutexGuard<'static, ()> {
    occluview_core::test_support::acquire_render_test_guard("thumbnail")
}

/// Renders a mesh through the guarded test rendering entry point.
pub(in crate::render_thumb) fn render_mesh_thumbnail(
    mesh: Mesh,
    spec: ThumbnailSpec,
    deadline: RenderDeadline,
) -> Result<Vec<u8>, ThumbnailError> {
    super::rendering::render_mesh_thumbnail(mesh, spec, deadline)
}
