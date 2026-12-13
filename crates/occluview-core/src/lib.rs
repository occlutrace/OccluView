//! `occluview-core`: pure units, math, mesh, scene and camera logic shared by
//! the app, the thumbnail renderer and the command-line tools.
//!
//! All lengths are in millimeters. The world frame is right-handed with +Y up.
//!
//! - [`units`]: [`Millimeters`] and source-unit interpretation.
//! - [`bbox`]: axis-aligned bounds and ray entry.
//! - [`mesh`]: vertices, triangles, textures, normals, picking and the BVH.
//! - [`scene`]: placed meshes, materials and scene-wide display state.
//! - [`camera`]: orbit camera, framing presets and pointer/scroll mapping.
//! - [`error`]: [`CoreError`] for mesh construction and geometry operations.
//!
//! Production code performs no I/O and contains no `unsafe`. The optional
//! `test-support` feature adds fixtures that may touch the filesystem.

#![cfg_attr(not(test), deny(clippy::panic))]
#![forbid(unsafe_code)]
// Test code may use unwrap/expect, float comparisons, and numeric casts.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::float_cmp,
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_lossless,
        clippy::cast_possible_wrap,
    )
)]

pub mod bbox;
pub mod camera;
pub mod error;
pub mod mesh;
pub mod scene;
pub mod units;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use bbox::Aabb;
pub use camera::{
    orbit_delta_from_pointer_motion, zoom_factor_from_scroll, Camera, CameraAxisView, CameraPreset,
    CameraProjection, BBOX_FRAME_FILL, CAD_ORBIT_DRAG_GAIN, CAD_ZOOM_SCROLL_SENSITIVITY,
    MIN_ORTHOGRAPHIC_HEIGHT_MM,
};
pub use error::CoreError;
pub use mesh::{
    accumulate_smooth_normals, LiveRayPick, Mesh, MeshBuilder, MeshKind, MeshTexture,
    PrincipalFrame, Vertex,
};
pub use scene::{
    OverlayKind, Scene, SceneMesh, SceneMeshId, ScenePickHit, DEFAULT_UNTEXTURED_MESH_TINT,
};
pub use units::{Millimeters, SourceUnit, UnitConfidence, UnitInterpretation};
