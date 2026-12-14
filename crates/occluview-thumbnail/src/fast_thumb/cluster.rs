//! Surface clustering for the decimating thumbnail readers.
//!
//! Bounds come from a trimmed sample of positions, then every triangle corner is
//! welded to one representative vertex per cell of a `grid^3` lattice. Non-finite
//! corners, degenerate triangles, and exact repeats are dropped, so a dense scan
//! becomes a small surface surrogate instead of millions of triangles.

use std::collections::{HashMap, HashSet};

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_formats::FormatError;

/// Points kept when a vertex-only file becomes a point cloud.
pub(super) const FAST_POINT_CLOUD_TARGET: usize = 32_000;

/// Positions sampled for the robust per-axis bounds.
pub(super) const ROBUST_BOUNDS_SAMPLE_LIMIT: usize = 16_384;

/// Lattice cells per axis for the surface surrogate.
pub(super) const CLUSTER_GRID_CELLS: u32 = 256;

/// Step that keeps at most `target` items: 1 when `total <= target`,
/// otherwise `ceil(total / target)`. `target` must be non-zero.
pub(super) fn sample_stride(total: usize, target: usize) -> usize {
    if total <= target {
        1
    } else {
        total.div_ceil(target)
    }
}

/// Collects finite positions for a trimmed per-axis range.
#[derive(Default)]
pub(super) struct RobustBoundsSampler {
    xs: Vec<f32>,
    ys: Vec<f32>,
    zs: Vec<f32>,
}

impl RobustBoundsSampler {
    pub(super) fn with_capacity(sample_limit: usize) -> Self {
        Self {
            xs: Vec::with_capacity(sample_limit),
            ys: Vec::with_capacity(sample_limit),
            zs: Vec::with_capacity(sample_limit),
        }
    }

    pub(super) fn push(&mut self, position: [f32; 3]) {
        let v = Vec3::from_array(position);
        if v.is_finite() {
            self.xs.push(v.x);
            self.ys.push(v.y);
            self.zs.push(v.z);
        }
    }

    /// Robust `(min, max)` box, or `None` if no finite position was recorded.
    pub(super) fn finish(mut self) -> Option<(Vec3, Vec3)> {
        let (min_x, max_x) = robust_axis_range(&mut self.xs)?;
        let (min_y, max_y) = robust_axis_range(&mut self.ys)?;
        let (min_z, max_z) = robust_axis_range(&mut self.zs)?;
        Some((
            Vec3::new(min_x, min_y, min_z),
            Vec3::new(max_x, max_y, max_z),
        ))
    }
}

/// Sorted `(min, max)` after dropping the lowest and highest 1% of samples.
/// The trim is at least one sample per side and at most a tenth, and is skipped
/// below 128 samples.
pub(super) fn robust_axis_range(values: &mut [f32]) -> Option<(f32, f32)> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    let len = values.len();
    let trim = if len < 128 {
        0
    } else {
        (len / 100).clamp(1, len / 10)
    };
    Some((values[trim], values[len - 1 - trim]))
}

/// Welds triangle corners onto one representative vertex per cell of a `grid^3`
/// lattice over the robust bounds.
pub(super) struct SurfaceGridCluster {
    min: Vec3,
    max: Vec3,
    /// `grid / extent` per axis; zero on a degenerate axis.
    scale: Vec3,
    last_cell: u32,
    grid: u64,
    cells: HashMap<u64, u32>,
    seen_triangles: HashSet<[u32; 3]>,
    builder: MeshBuilder,
    emitted: usize,
}

impl SurfaceGridCluster {
    pub(super) fn new(name: &'static str, min: Vec3, max: Vec3, grid: u32) -> Self {
        let grid = grid.max(1);
        let max = max.max(min);
        let extent = max - min;
        let axis_scale = |e: f32| {
            if e > f32::EPSILON {
                grid as f32 / e
            } else {
                0.0
            }
        };
        Self {
            min,
            max,
            scale: Vec3::new(
                axis_scale(extent.x),
                axis_scale(extent.y),
                axis_scale(extent.z),
            ),
            last_cell: grid - 1,
            grid: u64::from(grid),
            cells: HashMap::new(),
            seen_triangles: HashSet::new(),
            builder: MeshBuilder::new().with_name(name),
            emitted: 0,
        }
    }

    fn cell_key(&self, position: [f32; 3]) -> u64 {
        // `f32 as u32` saturates negatives to 0; `.min(last_cell)` caps the top edge.
        let axis = |value: f32, min: f32, scale: f32| -> u64 {
            u64::from((((value - min) * scale) as u32).min(self.last_cell))
        };
        let cx = axis(position[0], self.min.x, self.scale.x);
        let cy = axis(position[1], self.min.y, self.scale.y);
        let cz = axis(position[2], self.min.z, self.scale.z);
        cx + cy * self.grid + cz * self.grid * self.grid
    }

    /// Representative index for `vertex`'s cell; the position is clamped into the robust box first.
    fn corner(&mut self, mut vertex: Vertex) -> u32 {
        vertex.position = Vec3::from_array(vertex.position)
            .clamp(self.min, self.max)
            .to_array();
        let key = self.cell_key(vertex.position);
        if let Some(&index) = self.cells.get(&key) {
            return index;
        }
        let index = self.builder.push_vertex(vertex);
        self.cells.insert(key, index);
        index
    }

    pub(super) fn push_triangle(&mut self, a: Vertex, b: Vertex, c: Vertex) {
        // A non-finite corner would become a representative, so drop the whole triangle.
        if !Vec3::from_array(a.position).is_finite()
            || !Vec3::from_array(b.position).is_finite()
            || !Vec3::from_array(c.position).is_finite()
        {
            return;
        }
        let ia = self.corner(a);
        let ib = self.corner(b);
        let ic = self.corner(c);
        if ia == ib || ib == ic || ia == ic {
            return;
        }
        if self.seen_triangles.insert([ia, ib, ic]) {
            self.builder.push_triangle(ia, ib, ic);
            self.emitted += 1;
        }
    }

    pub(super) fn triangle_count(&self) -> usize {
        self.emitted
    }

    pub(super) fn build(self) -> Result<Mesh, FormatError> {
        self.builder.build().map_err(FormatError::Core)
    }
}
