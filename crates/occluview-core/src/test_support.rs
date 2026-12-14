//! Fixtures and setup helpers for workspace tests, also exported under the
//! `test-support` feature. Every helper failure is a test failure.
// Fixtures are test-only; recovering from their failure helps nobody.
#![allow(clippy::missing_errors_doc, clippy::missing_panics_doc)]

mod fixtures;
mod gpu;
mod mesh;

pub use fixtures::*;
pub use gpu::*;
pub use mesh::*;
