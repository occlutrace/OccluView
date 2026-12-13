//! Synthetic-only registration fixtures; truth never enters registration inputs.
//!
//! Gaussian noise uses an independently expressed Box-Muller transform
//! (<https://doi.org/10.1214/aoms/1177706645>); streams are fixed and separate
//! for independently sampled surfaces, and no operating-system randomness is
//! used. Random state comes from a SplitMix64 mixer.
#![allow(
    dead_code,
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
