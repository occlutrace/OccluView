//! `occluview-render` - the wgpu renderer.
//!
//! Shared by the live GUI (`occluview-app`) and the offscreen thumbnail renderer:
//! one camera, one vertex layout. WGSL source lives in `shaders/`.

#![forbid(unsafe_code)]
// GPU sizes cross usize, u64 and u32 by nature.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod camera;
pub mod clipping;
pub mod contact_texture;
pub mod cut_camera;
pub mod error;
pub mod gpu;
pub mod mesh_uniform;
pub mod offscreen;
pub mod pipeline;
pub mod sculpt_cursor;
pub mod texture;

pub use camera::{camera_ortho_proj_matrix, camera_view_matrix, GpuCamera};
pub use clipping::{ClipPlane, CutViewSpec};
pub use contact_texture::{ContactFieldTexels, GpuContactMaterial, FIELD_FAR_SENTINEL_MM};
pub use cut_camera::{
    cut_view_camera, cut_view_camera_focused, cut_view_camera_focused_with_up, slice_view_basis,
    slice_view_basis_with_up,
};
pub use error::RenderError;
pub use gpu::GpuMesh;
pub use mesh_uniform::{GpuMeshUniform, CONTACT_STOP_CAPACITY};
pub use offscreen::{
    AdapterPolicy, AdapterResult, ClippedMeshRequest, ContactPaintSource, CutMeshRequest,
    Offscreen, PreparedScene, PreparedSceneClipRequest, PreparedSceneSource, PreparedSceneTopology,
    PreparedSceneUpdate, PreparedViewportClipRequest, PreparedViewportRequest, RenderDeadline,
    SceneDrawEntry, SculptBufferUpdateStats, SculptFaceUpdate, SculptSurfaceFeedbackRequest,
    SculptTopologyDelta, SculptVertexUpdate, ThumbnailSpec, ViewportSpec,
};
pub use pipeline::{live_depth_format, Renderer};
pub use sculpt_cursor::{
    sculpt_surface_light_intensity, sculpt_tool_length, SculptBrushUniform, SculptFeedbackStyle,
    SculptToolShape, SculptToolUniform,
};
pub use texture::GpuTexture;
