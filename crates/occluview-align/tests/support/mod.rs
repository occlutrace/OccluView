//! Synthetic-only registration fixtures. Fixed streams and Box-Muller noise;
//! no OS randomness.
#![allow(
    dead_code,
    unused_imports,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    unreachable_pub,
    reason = "shared fixtures are used across test binaries and convert small non-negative fixture counts"
)]

pub mod arch;
pub mod identity;
pub mod metrics;
pub mod operators;

mod mesh;
mod request;
mod rng;

pub use mesh::SyntheticMesh;
pub use request::{TEST_SEARCH_SAFETY_ALLOWANCE, alignment_input};
pub use rng::{NoiseSpec, Rng};
