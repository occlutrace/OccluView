//! Fixtures and setup helpers for workspace tests, also exported under the
//! `test-support` feature. Panics and missing error docs are deliberate: every
//! helper failure is a test failure.
#![allow(clippy::missing_errors_doc, clippy::missing_panics_doc)]

mod fixtures;
mod gpu;
mod mesh;

pub use fixtures::*;
pub use gpu::*;
pub use mesh::*;
