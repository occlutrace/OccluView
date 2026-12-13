//! Synthetic dental-arch surfaces with analytic normals and derivatives,
//! assembled test meshes, and primitive negative controls. Lengths are
//! millimetres; the geometry is not anatomical or clinical.
mod mesh;
mod surface;

pub use mesh::{
    cylinder, dense_stress_plane, dental_arch, negative_arch_pair, plane, prosthesis_shell,
    sphere,
};
pub use surface::{analytic_normal, band, palate, ArchSpec};
