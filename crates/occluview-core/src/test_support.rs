//! Fixtures and setup helpers for workspace tests; available to this crate's tests
//! and to dependents that enable the `test-support` feature.
#![expect(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    reason = "fixture signatures document inputs and outputs only; error and panic sections are omitted"
)]

mod files;
mod gpu;
mod mesh;

pub use files::{
    append_binary_stl_facet, append_binary_stl_triangle, binary_stl, binary_stl_with_header,
    minimal_triangle_glb_chunks,
};
pub use gpu::{acquire_render_test_guard, report_gpu_test_skip};
pub use mesh::{
    coarse_ridge_mesh, colored_uv_triangle_mesh, quad_mesh, render_triangle_mesh,
    simple_triangle_mesh, two_triangle_mesh,
};
