//! Synthetic dental-arch surfaces with exact analytic derivatives and normals,
//! assembled test meshes, and primitive negative controls.
//!
//! Lengths are millimetres. All geometry is synthetic; this is not an
//! anatomical model or a clinical corpus.
mod mesh;
mod surface;

pub use mesh::{
    cylinder, dense_stress_plane, dental_arch, negative_arch_pair, plane, prosthesis_shell,
    sphere,
};
pub use surface::{analytic_normal, band, palate, ArchSpec};
