//! Synthetic dental-arch test surfaces and meshes in millimeters; not anatomical.

#![allow(
    unreachable_pub,
    reason = "integration test support modules are crate-local fixtures"
)]

mod mesh;
mod surface;

pub use mesh::{cylinder, dental_arch, negative_arch_pair, plane, prosthesis_shell, sphere};
pub use surface::{ArchSpec, analytic_normal, band, palate};
