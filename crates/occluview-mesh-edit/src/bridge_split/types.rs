use crate::MeshEditBuffers;
use glam::Vec3;

/// World- or adapter-normalized separator-disc placement for one bridge split.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BridgeSplitRequest {
    /// Disc center, in millimetres.
    pub center: Vec3,
    /// Disc normal. Normalized before use; must be finite and not near-zero.
    pub normal: Vec3,
    /// Material removed between the two cap planes, in millimetres.
    pub kerf_mm: f32,
    /// Selected separator-disc radius, in millimetres.
    pub disc_radius_mm: f32,
    /// Safety ceiling for the selected disc radius, in millimetres.
    pub max_disc_radius_mm: f32,
}

/// Operation statistics.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeSplitReport {
    /// Input triangle count.
    pub input_triangles: usize,
    /// Output triangle count in Part A.
    pub part_a_triangles: usize,
    /// Output triangle count in Part B.
    pub part_b_triangles: usize,
    /// Applied kerf, in millimetres.
    pub kerf_mm: f32,
    /// Applied disc radius, in millimetres.
    pub disc_radius_mm: f32,
    /// Smallest radius that fully spans the removed kerf slab, in millimetres.
    pub required_disc_radius_mm: f32,
    /// Number of simple cut loops capped on Part A.
    pub part_a_cut_loops: usize,
    /// Number of simple cut loops capped on Part B.
    pub part_b_cut_loops: usize,
    /// Whether both outputs are closed manifold parts.
    pub parts_closed: bool,
}

/// Two validated bridge parts produced atomically by the split kernel.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeSplitResult {
    /// Geometry on the positive side of the kerf slab.
    pub part_a: MeshEditBuffers,
    /// Geometry on the negative side of the kerf slab.
    pub part_b: MeshEditBuffers,
    /// Deterministic operation statistics.
    pub report: BridgeSplitReport,
}

/// Two surface pieces produced when the source is an open dental surface.
///
/// The outputs are not claimed to be manufacturing solids: natural source
/// borders are preserved instead of being capped speculatively.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSplitResult {
    /// Surface geometry on the positive side of the kerf slab.
    pub part_a: MeshEditBuffers,
    /// Surface geometry on the negative side of the kerf slab.
    pub part_b: MeshEditBuffers,
    /// Operation statistics. `parts_closed` is always false for this path.
    pub report: BridgeSplitReport,
}
