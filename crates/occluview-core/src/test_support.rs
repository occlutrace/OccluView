//! Fixtures and setup helpers for workspace tests; crates that enable the
//! `test-support` feature can use them in their own tests. Mesh fixtures
//! report rejected data through `Option`/`Result`; the render guard panics
//! rather than run with a broken runtime directory.
#![allow(clippy::missing_errors_doc, clippy::missing_panics_doc)]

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
