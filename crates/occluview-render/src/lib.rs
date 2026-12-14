//! `occluview-render`: the wgpu renderer behind the live GUI viewport, the shell
//! preview pane and the headless thumbnail worker.
//!
//! [`Renderer`] owns the device, queue and pipelines. [`Offscreen`] renders
//! prepared scenes into RGBA8 textures and reads rows back top-down without
//! padding. WGSL sources live in `shaders/`.
//!
//! Group 1 is the per-mesh uniform. Its Rust mirror, [`GpuMeshUniform`], is
//! pinned field by field to the `MeshUniform` WGSL struct. The contact ramp is
//! a fixed stop table and the contact field is decoded from raw `f32` bytes in
//! the vertex stage, never filtered as color.
//!
//! The crate forbids `unsafe`. Cast lints are relaxed crate-wide because GPU
//! sizes and counts cross `usize`, `u32` and `u64`.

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
/// [`RenderError`] variants for GPU surface, readback, and adapter failures.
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
