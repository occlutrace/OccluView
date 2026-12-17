//! Test-guarded thumbnail rendering entry points.

use occluview_core::Mesh;
use occluview_render::{AdapterPolicy, RenderDeadline, ThumbnailSpec};

use crate::ThumbnailError;

/// Serializes test renders and delegates to the production implementation.
pub(in crate::render_thumb) fn render_mesh_thumbnail(
    mesh: Mesh,
    spec: ThumbnailSpec,
    deadline: RenderDeadline,
) -> Result<Vec<u8>, ThumbnailError> {
    let _guard = super::super::test_support::acquire_render_guard();
    super::production::render_mesh_thumbnail(mesh, spec, deadline)
}

/// Serializes test renders with a custom adapter policy and delegates.
pub(in crate::render_thumb) fn render_mesh_thumbnail_with_adapter_policy(
    mesh: Mesh,
    spec: ThumbnailSpec,
    deadline: RenderDeadline,
    adapter_policy: AdapterPolicy,
) -> Result<Vec<u8>, ThumbnailError> {
    let _guard = super::super::test_support::acquire_render_guard();
    super::production::render_mesh_thumbnail_with_adapter_policy(
        mesh,
        spec,
        deadline,
        adapter_policy,
    )
}
