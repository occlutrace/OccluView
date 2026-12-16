//! `occluview-render`: the wgpu renderer behind the live GUI viewport, the shell
//! preview pane and the headless thumbnail worker. WGSL sources live in `shaders/`;
//! the crate forbids `unsafe`.

#![forbid(unsafe_code)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "GPU and viewport sizes cross usize, u64, u32 and f32"
)]
#![cfg_attr(
    test,
    allow(
        clippy::float_cmp,
        reason = "render tests compare exact shader and geometry outputs"
    )
)]

pub mod camera;
pub mod clipping;
pub mod contact_texture;
pub mod cut_camera;
pub mod error;
mod gpu;
pub mod mesh_uniform;
pub mod offscreen;
pub mod pipeline;
pub mod sculpt_cursor;
pub mod texture;

pub use camera::{GpuCamera, camera_ortho_proj_matrix, camera_view_matrix};
pub use clipping::{ClipPlane, CutViewSpec};
pub use contact_texture::{ContactFieldTexels, FIELD_FAR_SENTINEL_MM};
pub use cut_camera::{
    cut_view_camera, cut_view_camera_focused, cut_view_camera_focused_with_up, slice_view_basis,
    slice_view_basis_with_up,
};
pub use error::RenderError;
pub use gpu::{SculptBufferUpdateStats, SculptFaceUpdate, SculptTopologyDelta, SculptVertexUpdate};
pub use mesh_uniform::{CONTACT_STOP_CAPACITY, GpuMeshUniform};
pub use offscreen::{
    AdapterPolicy, AdapterResult, ClippedMeshRequest, ContactPaintSource, CutMeshRequest,
    Offscreen, PreparedScene, PreparedSceneClipRequest, PreparedSceneDrawRequest,
    PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate, PreparedViewportClipRequest,
    PreparedViewportRequest, RenderDeadline, SceneDrawEntry, SculptSurfaceFeedbackRequest,
    ThumbnailSpec, ViewportSpec,
};
pub use pipeline::{Renderer, live_depth_format};
pub use sculpt_cursor::{
    SculptBrushUniform, SculptFeedbackStyle, SculptToolShape, SculptToolUniform,
    sculpt_surface_light_intensity, sculpt_tool_length,
};
pub use texture::GpuTexture;
