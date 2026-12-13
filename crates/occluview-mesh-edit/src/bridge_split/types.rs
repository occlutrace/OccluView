use crate::MeshEditBuffers;
use glam::Vec3;

/// Separator-disc placement for one bridge split, in world or adapter space.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BridgeSplitRequest {
    pub center: Vec3,
    /// Normalized before use; must be finite and not near-zero.
    pub normal: Vec3,
    pub kerf_mm: f32,
    pub disc_radius_mm: f32,
    /// Ceiling on the applied disc radius.
    pub max_disc_radius_mm: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeSplitReport {
    pub input_triangles: usize,
    pub part_a_triangles: usize,
    pub part_b_triangles: usize,
    pub kerf_mm: f32,
    pub disc_radius_mm: f32,
    /// Smallest radius that spans the removed kerf slab.
    pub required_disc_radius_mm: f32,
    pub part_a_cut_loops: usize,
    pub part_b_cut_loops: usize,
    /// Both outputs are closed manifold parts.
    pub parts_closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BridgeSplitResult {
    /// Geometry on the positive side of the kerf slab.
    pub part_a: MeshEditBuffers,
    /// Geometry on the negative side of the kerf slab.
    pub part_b: MeshEditBuffers,
    pub report: BridgeSplitReport,
}

/// Two surface pieces from an open dental surface. Source borders are kept,
/// not capped.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSplitResult {
    /// Geometry on the positive side of the kerf slab.
    pub part_a: MeshEditBuffers,
    /// Geometry on the negative side of the kerf slab.
    pub part_b: MeshEditBuffers,
    /// `parts_closed` is always false on this path.
    pub report: BridgeSplitReport,
}
