use super::MeshEditError;

/// Product-neutral vertex payload; do not weld by position alone.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct EditVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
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

/// Connectivity model of an edit payload.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum MeshTopology {
    /// Indexed triangles, three indices per face.
    #[default]
    TriangleMesh,
    PointCloud,
}

/// Vertex and index buffers with the topology they follow.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshEditBuffers {
    pub vertices: Vec<EditVertex>,
    pub indices: Vec<u32>,
    pub topology: MeshTopology,
}

impl MeshEditBuffers {
    /// Triangle count as the index length divided by three.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

/// Source of attributes for vertices created during an edit.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GeneratedVertexPolicy {
    InterpolateBoundary,
}

/// Attribute rules applied when an edit creates geometry.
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

/// Options that control a mesh edit and its output.
// No `Eq`: `max_rim_perimeter_mm` is an `f32`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MeshEditOptions {
    pub compact_vertices: bool,
    /// Hard ceiling on boundary loop length, in edges; a selection raises it.
    pub max_boundary_loop: usize,
    pub attribute_policy: MeshEditAttributePolicy,
    pub max_rim_perimeter_mm: Option<f32>,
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
    /// Validate option values.
    /// # Errors
    /// [`MeshEditError::InvalidOptions`] when a loop is zero or a perimeter cap is not positive and finite.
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

/// Per-triangle selection mask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceSelection {
    selected_faces: Vec<bool>,
}

impl FaceSelection {
    /// Wrap a per-triangle mask.
    #[must_use]
    pub fn new(selected_faces: Vec<bool>) -> Self {
        Self { selected_faces }
    }

    /// Borrow the raw mask.
    #[must_use]
    pub fn as_slice(&self) -> &[bool] {
        &self.selected_faces
    }

    /// Number of triangles the mask covers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.selected_faces.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.selected_faces.is_empty()
    }

    /// Number of entries set to `true`.
    #[must_use]
    pub fn selected_count(&self) -> usize {
        self.selected_faces
            .iter()
            .filter(|selected| **selected)
            .count()
    }

    /// Require one entry per triangle.
    /// # Errors
    /// [`MeshEditError::InvalidSelectionLength`] when the length differs from `triangle_count`.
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

/// Non-fatal issue detected during an edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshEditWarning {
    DegenerateGeometry,
}

/// Counts and warnings describing one edit.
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
    pub skipped_partial_rims: usize,
    pub healed_rims: usize,
    pub warnings: Vec<MeshEditWarning>,
}

/// Edited mesh together with its report.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshEditResult {
    pub mesh: MeshEditBuffers,
    pub report: MeshEditReport,
}
