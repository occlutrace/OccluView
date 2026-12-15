//! Synthetic-only registration fixtures. Fixed streams and Box-Muller noise;
//! no OS randomness.
#![allow(
    dead_code, // Each test binary uses a subset of the shared fixtures.
    unused_imports, // Re-exports serve test binaries that import different subsets.
    clippy::cast_precision_loss, // Fixture grids and vertex ids convert to f64.
    clippy::cast_possible_truncation, // Positions store as f32; counts index u32 ids.
    clippy::cast_sign_loss, // Fixture dimensions and indices are non-negative.
)]

pub mod arch;
pub mod identity;
pub mod metrics;
pub mod operators;

mod mesh;
mod request;
mod rng;

pub use mesh::SyntheticMesh;
pub use request::{alignment_input, TEST_SEARCH_SAFETY_ALLOWANCE};
pub use rng::{NoiseSpec, Rng};
