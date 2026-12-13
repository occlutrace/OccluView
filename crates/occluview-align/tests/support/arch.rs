//! Synthetic dental-arch test surfaces and meshes in millimetres; not anatomical.
mod mesh;
mod surface;

pub use mesh::{
    cylinder, dense_stress_plane, dental_arch, negative_arch_pair, plane, prosthesis_shell,
    sphere,
};
pub use surface::{analytic_normal, band, palate, ArchSpec};
