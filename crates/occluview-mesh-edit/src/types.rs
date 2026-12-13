use super::MeshEditError;

/// Product-neutral vertex payload. Kernels must not weld by position alone.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct EditVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// sRGBA, packed 0..=255; white often means no color.
    pub color: [u8; 4],
    pub uv: [f32; 2],
}

impl EditVertex {
    /// Construct a white vertex with zero normal and zero UV.
    #[must_use]
    pub const fn at(position: [f32; 3]) -> Self {
        Self {
            position,
            normal: [0.0; 3],
            color: [255, 255, 255, 255],
            uv: [0.0; 2],
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum MeshTopology {
    #[default]
    TriangleMesh,
    /// Face edits reject it.
    PointCloud,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshEditBuffers {
    pub vertices: Vec<EditVertex>,
    pub indices: Vec<u32>,
    pub topology: MeshTopology,
}

impl MeshEditBuffers {
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GeneratedVertexPolicy {
    InterpolateBoundary,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MeshEditAttributePolicy {
    pub generated_vertex_policy: GeneratedVertexPolicy,
}

impl Default for MeshEditAttributePolicy {
    fn default() -> Self {
        Self {
            generated_vertex_policy: GeneratedVertexPolicy::InterpolateBoundary,
        }
    }
}

// No `Eq`: `max_rim_perimeter_mm` is an `f32`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MeshEditOptions {
    pub compact_vertices: bool,
    /// Hard ceiling on boundary loop length, in edges; a selection raises it.
    pub max_boundary_loop: usize,
    pub attribute_policy: MeshEditAttributePolicy,
    /// Optional rim perimeter cap in millimetres; `None` means no cap.
    pub max_rim_perimeter_mm: Option<f32>,
    /// Whole-mesh fill only: leave the scan's natural outer boundary open.
    pub protect_scan_border: bool,
    pub heal_boundary_rims: bool,
}

impl Default for MeshEditOptions {
    fn default() -> Self {
        Self {
            compact_vertices: false,
            max_boundary_loop: 8192,
            attribute_policy: MeshEditAttributePolicy::default(),
            max_rim_perimeter_mm: None,
            protect_scan_border: true,
            heal_boundary_rims: false,
        }
    }
}

impl MeshEditOptions {
    /// Validate option values; [`MeshEditError::InvalidOptions`] when nonsensical.
    pub fn validate(self) -> Result<Self, MeshEditError> {
        if self.max_boundary_loop == 0 {
            return Err(MeshEditError::InvalidOptions {
                reason: "max_boundary_loop must be greater than zero".to_string(),
            });
        }
        if let Some(perimeter_mm) = self.max_rim_perimeter_mm {
            if !perimeter_mm.is_finite() || perimeter_mm <= 0.0 {
                return Err(MeshEditError::InvalidOptions {
                    reason: "max_rim_perimeter_mm must be finite and greater than zero".to_string(),
                });
            }
        }
        Ok(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceSelection {
    selected_faces: Vec<bool>,
}

impl FaceSelection {
    /// Construct a selection without validating its length.
    #[must_use]
    pub fn new(selected_faces: Vec<bool>) -> Self {
        Self { selected_faces }
    }

    #[must_use]
    pub fn as_slice(&self) -> &[bool] {
        &self.selected_faces
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.selected_faces.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.selected_faces.is_empty()
    }

    #[must_use]
    pub fn selected_count(&self) -> usize {
        self.selected_faces
            .iter()
            .filter(|selected| **selected)
            .count()
    }

    /// Require one entry per triangle; [`MeshEditError::InvalidSelectionLength`] on mismatch.
    pub fn validate_for_triangle_count(&self, triangle_count: usize) -> Result<(), MeshEditError> {
        let actual = self.len();
        if actual != triangle_count {
            return Err(MeshEditError::InvalidSelectionLength {
                expected: triangle_count,
                actual,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshEditWarning {
    DegenerateGeometry,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshEditReport {
    pub input_vertices: usize,
    pub input_triangles: usize,
    pub output_vertices: usize,
    pub output_triangles: usize,
    pub removed_triangles: usize,
    pub filled_holes: usize,
    pub skipped_border_rims: usize,
    pub skipped_oversize_rims: usize,
    pub skipped_damaged_rims: usize,
    /// Hole filling: rims a selection touches but does not hold.
    pub skipped_partial_rims: usize,
    pub healed_rims: usize,
    pub warnings: Vec<MeshEditWarning>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshEditResult {
    pub mesh: MeshEditBuffers,
    pub report: MeshEditReport,
}
