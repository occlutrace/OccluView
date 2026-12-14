//! Synthetic-only registration fixtures. Fixed streams and Box-Muller noise;
//! no OS randomness.
#![allow(
    dead_code, // Each test binary uses a subset of the shared fixtures.
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_cmp
)]

pub mod arch;
pub mod identity;
pub mod metrics;
pub mod operators;

mod mesh;
mod request;
mod rng;

pub use mesh::SyntheticMesh;
pub use request::alignment_input;
pub use rng::{NoiseSpec, Rng};
