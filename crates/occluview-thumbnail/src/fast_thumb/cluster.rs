use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_formats::FormatError;
use std::collections::{HashMap, HashSet};

pub(super) const FAST_POINT_CLOUD_TARGET: usize = 32_000;
/// Deterministic sample budget, in vertex positions, for [`RobustBoundsSampler`].
/// The clustering grid is sized from a trimmed box so a few far outliers cannot
/// collapse the model into one cell; a strided sample keeps the allocation O(1)
/// and stays large enough for the 1% trim to be a real percentile.
pub(super) const ROBUST_BOUNDS_SAMPLE_LIMIT: usize = 16_384;
/// Grid resolution (cells per axis) for the clustered surface path.
/// Sized to the default 256 px thumbnail so neighbouring cells rasterize as
/// adjacent pixels and leave no holes.
pub(super) const CLUSTER_GRID_CELLS: u32 = 256;

pub(super) fn sample_stride(total: usize, target: usize) -> usize {
    if total <= target {
        1
    } else {
        total.div_ceil(target)
    }
}

/// Per-axis outlier-robust box for grid sizing.
/// Accumulates a bounded sample of finite positions and trims ~1% at each end,
/// matching the renderer's `render_thumb::rendering::robust_range`.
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

    /// Record one candidate position; non-finite positions are ignored so they
    /// can never bias the grid bounds.
    pub(super) fn push(&mut self, position: [f32; 3]) {
        let v = Vec3::from_array(position);
        if v.is_finite() {
            self.xs.push(v.x);
            self.ys.push(v.y);
            self.zs.push(v.z);
        }
    }

    /// Reduce the sample to a robust `(min, max)` box, or `None` if no finite
    /// position was ever recorded (fully non-finite / empty input).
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

/// Sort a finite axis sample and trim ~1% off each end so a few far outliers
/// cannot set the axis bounds. Matches the trim policy the renderer uses for
/// framing (`render_thumb::rendering::robust_range`): no trim below 128
/// samples, otherwise `len/100` clamped to `[1, len/10]`.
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

/// Vertex-clustering decimator for triangle soups.
/// Vertices weld onto a coarse grid; degenerate, duplicate, and non-finite
/// triangles are discarded and far outliers clamp into the grid bounds.
pub(super) struct SurfaceGridCluster {
    min: Vec3,
    /// Upper corner of the robust box. Representatives are clamped into
    /// `[min, max]` so a far outlier welds to the border at box scale.
    max: Vec3,
    /// `grid / extent` per axis; 0 on a degenerate (zero-extent) axis so a flat
    /// mesh clusters on the remaining two axes instead of collapsing to a line.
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
        // Guard against an inverted/degenerate robust box before deriving scale.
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
        // `f32 as u32` saturates negatives to 0; `.min(last_cell)` caps the
        // upper edge, so every finite coordinate lands in a valid cell.
        let axis = |value: f32, min: f32, scale: f32| -> u64 {
            u64::from((((value - min) * scale) as u32).min(self.last_cell))
        };
        let cx = axis(position[0], self.min.x, self.scale.x);
        let cy = axis(position[1], self.min.y, self.scale.y);
        let cz = axis(position[2], self.min.z, self.scale.z);
        cx + cy * self.grid + cz * self.grid * self.grid
    }

    /// Insert a triangle corner and return its clustered vertex index.
    /// The first vertex in a cell becomes the representative; the position is
    /// clamped into the robust box so an outlier cannot inflate the output bbox.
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
        // A non-finite corner would cast to cell 0 or the border cell and become
        // a representative, so the whole triangle is dropped.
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

    /// Number of triangles emitted so far (after degenerate/duplicate culling).
    pub(super) fn triangle_count(&self) -> usize {
        self.emitted
    }

    pub(super) fn build(self) -> Result<Mesh, FormatError> {
        self.builder.build().map_err(FormatError::Core)
    }
}
