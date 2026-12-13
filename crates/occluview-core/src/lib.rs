//! `occluview-core`: pure logic for OccluView, free of I/O, GPU and platform
//! concerns. It holds units, math, the mesh model, the scene graph and the
//! camera; the renderer and the file loaders build on it.
//!
//! - Fallible operations return typed errors; runtime lints restrict
//!   `unwrap`/`expect`/`panic!` but cannot prove indexing or dependency calls
//!   safe.
//! - **`Send + Sync`**: public types are shareable across threads.
//! - Millimeter units ([`units::Millimeters`]) in a right-handed Y-up frame.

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
