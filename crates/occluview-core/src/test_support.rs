//! Fixtures and setup helpers for workspace tests, also exported under the
//! `test-support` feature. Mesh and file fixtures report rejected data through
//! `Option`/`Result`; the render guard panics rather than run with a broken
//! runtime directory.
#![allow(clippy::missing_errors_doc, clippy::missing_panics_doc)]

mod fixtures;
mod gpu;
mod mesh;

pub use fixtures::*;
pub use gpu::*;
pub use mesh::*;
