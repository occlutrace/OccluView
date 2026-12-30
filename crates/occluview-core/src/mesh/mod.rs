//! Mesh data model: vertices, triangle indices, optional texture, and cached
//! bounds, principal frame and picking tree. File parsing, GPU upload and
//! rendering live elsewhere.

mod builder;
mod bvh;
mod delta;
mod live_pick;
mod memory;
mod normals;
mod pick;
mod principal_axis;
mod sculpt;
mod texture;
mod vertex;
mod welded;

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use glam::Vec3;
use rayon::prelude::*;

use crate::bbox::Aabb;
use crate::error::CoreError;

use bvh::TriangleBvh;

pub use builder::MeshBuilder;
pub use delta::MeshDelta;
pub use live_pick::LivePickTree;
pub use principal_axis::PrincipalFrame;
pub use texture::MeshTexture;
pub use vertex::Vertex;
pub use welded::WeldedFacets;

static NEXT_MESH_TOPOLOGY_ID: AtomicU64 = AtomicU64::new(1);

static NEXT_MESH_GEOMETRY_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy)]
enum MeshNormalPolicy {
    RepairForEditing,
    PreserveAuthored,
}

/// Whether a mesh holds indexed triangles or loose points.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum MeshKind {
    #[default]
    /// Indexed triangles, drawn from the index buffer.
    TriangleMesh,
    /// Loose points with no index buffer.
    PointCloud,
}

/// A ray query against a live sculpt snapshot; the BVH is owned by [`Mesh`].
#[derive(Clone, Copy, Debug)]
pub struct LiveRayPick<'a> {
    /// Snapshot positions, at least as many as the mesh holds.
    pub vertices: &'a [Vertex],
    /// Ascending, deduplicated triangle ordinals; the tree skips them by binary search.
    pub dirty_triangles: &'a [usize],
    /// Live topology when it changed; `None` uses the mesh's indices.
    pub indices: Option<&'a [u32]>,
    /// Ray start in mesh-local coordinates.
    pub origin: Vec3,
    /// Ray direction in mesh-local coordinates, normalized internally.
    pub direction: Vec3,
}

impl<'a> LiveRayPick<'a> {
    /// Build a pick without an explicit index buffer; the mesh's own indices are used.
    #[must_use]
    pub const fn new(
        vertices: &'a [Vertex],
        dirty_triangles: &'a [usize],
        origin: Vec3,
        direction: Vec3,
    ) -> Self {
        Self {
            vertices,
            dirty_triangles,
            indices: None,
            origin,
            direction,
        }
    }

    /// Use a live topology while the cached tree still covers unchanged faces.
    #[must_use]
    pub const fn with_indices(mut self, indices: &'a [u32]) -> Self {
        self.indices = Some(indices);
        self
    }
}

/// What one sample of a scan is, for readings that walk it by index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SampleUnit {
    Vertex,
    /// Read welded: each corner stands for one vertex of the unwelded soup.
    Corner,
}

/// Triangle mesh or point cloud with cached bounds, an optional cached principal frame, and a
/// lazy picking tree.
#[derive(Clone, Debug)]
pub struct Mesh {
    name: Option<String>,
    vertices: Vec<Vertex>,
    /// Indices into `vertices`; length is a multiple of 3.
    indices: Vec<u32>,
    has_vertex_colors: bool,
    has_uvs: bool,
    /// The source says it carries texture coordinates, so zeros are coordinates too.
    uvs_declared: bool,
    kind: MeshKind,
    /// Millimeters per coordinate unit, for the physical distance normal smoothing joins at.
    mm_per_unit: f32,
    texture: Option<MeshTexture>,
    cached_bbox: Arc<OnceLock<Aabb>>,
    cached_principal_frame: Arc<OnceLock<Option<PrincipalFrame>>>,
    topology_id: u64,
    geometry_id: u64,
    sample_unit: SampleUnit,
    bvh: Arc<OnceLock<TriangleBvh>>,
}

impl Mesh {
    /// Empty triangle mesh with default state and fresh ids.
    #[must_use]
    #[inline]
    pub fn empty() -> Self {
        Self {
            name: None,
            vertices: Vec::new(),
            indices: Vec::new(),
            has_vertex_colors: false,
            has_uvs: false,
            uvs_declared: false,
            kind: MeshKind::default(),
            mm_per_unit: 1.0,
            texture: None,
            cached_bbox: Arc::new(OnceLock::from(Aabb::EMPTY)),
            cached_principal_frame: Arc::new(OnceLock::from(None)),
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            sample_unit: SampleUnit::Vertex,
            bvh: Arc::new(OnceLock::new()),
        }
    }

    /// Point cloud from vertices alone, with bounds and principal frame precomputed.
    #[must_use]
    pub fn point_cloud(name: Option<String>, vertices: Vec<Vertex>) -> Self {
        let summary = VertexSummary::of(&vertices);
        let cached_principal_frame = principal_frame_of_vertices(&vertices);
        Self {
            name,
            vertices,
            indices: Vec::new(),
            has_vertex_colors: summary.has_vertex_colors,
            has_uvs: summary.has_uvs,
            uvs_declared: false,
            kind: MeshKind::PointCloud,
            mm_per_unit: 1.0,
            texture: None,
            cached_bbox: summary.bbox,
            cached_principal_frame: Arc::new(OnceLock::from(cached_principal_frame)),
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            sample_unit: SampleUnit::Vertex,
            bvh: Arc::new(OnceLock::new()),
        }
    }

    /// Build an editable triangle mesh. With a non-empty index buffer, missing normals are
    /// filled from smoothed normals, an all-usable authored field on more than 100 vertices
    /// is replaced when more than a quarter of normals disagree with the smoothed normal
    /// (dot below 0.85), and normals at positions with the same coincident-position key are
    /// merged when their dot product reaches the duplicate-normal threshold.
    ///
    /// # Errors
    /// [`CoreError::IndexCountNotMultipleOfThree`] or [`CoreError::IndexOutOfRange`].
    pub fn new(
        name: Option<String>,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        Self::new_in_unit(1.0, name, vertices, indices)
    }

    /// [`Mesh::new`] for coordinates in a unit of `mm_per_unit` millimeters, so that positions
    /// are joined for smoothing at the same physical distance whatever the unit.
    ///
    /// # Errors
    /// Same shape errors as [`Mesh::new`].
    pub fn new_in_unit(
        mm_per_unit: f32,
        name: Option<String>,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        let repair = MeshNormalPolicy::RepairForEditing;
        Self::new_with_normal_policy(name, vertices, indices, repair, mm_per_unit)
    }

    /// [`Mesh::new`] for geometry derived from `source`, in its unit.
    ///
    /// # Errors
    /// Same shape errors as [`Mesh::new`].
    pub fn new_like(
        source: &Self,
        name: Option<String>,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        Self::new_in_unit(source.mm_per_unit, name, vertices, indices)
    }

    /// Whether one coordinate unit is one millimeter.
    #[must_use]
    pub fn is_in_millimeters(&self) -> bool {
        self.mm_per_unit.to_bits() == 1.0_f32.to_bits()
    }

    /// Take the unit of `source` for a mesh derived from it without normal repair.
    pub fn inherit_unit(&mut self, source: &Self) {
        self.mm_per_unit = source.mm_per_unit;
    }

    /// Build a triangle mesh without normal repair, keeping every authored normal as supplied and
    /// leaving absent normals zero.
    ///
    /// # Errors
    /// Same shape errors as [`Mesh::new`].
    pub fn new_preserving_sculpt_normals(
        name: Option<String>,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        let preserve = MeshNormalPolicy::PreserveAuthored;
        Self::new_with_normal_policy(name, vertices, indices, preserve, 1.0)
    }

    fn new_with_normal_policy(
        name: Option<String>,
        mut vertices: Vec<Vertex>,
        indices: Vec<u32>,
        normal_policy: MeshNormalPolicy,
        mm_per_unit: f32,
    ) -> Result<Self, CoreError> {
        Self::validate_shape(&vertices, &indices)?;
        if !indices.is_empty() && matches!(normal_policy, MeshNormalPolicy::RepairForEditing) {
            normals::repair_vertex_normals(&mut vertices, &indices, mm_per_unit);
        }
        let summary = VertexSummary::of(&vertices);
        // A sculpt commit waits for this constructor, and its frame is rarely asked for.
        let cached_principal_frame = Arc::new(match normal_policy {
            MeshNormalPolicy::RepairForEditing => {
                OnceLock::from(principal_frame_of_vertices(&vertices))
            }
            MeshNormalPolicy::PreserveAuthored => OnceLock::new(),
        });
        Ok(Self {
            name,
            vertices,
            indices,
            has_vertex_colors: summary.has_vertex_colors,
            has_uvs: summary.has_uvs,
            uvs_declared: false,
            kind: MeshKind::TriangleMesh,
            mm_per_unit,
            texture: None,
            cached_bbox: summary.bbox,
            cached_principal_frame,
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            sample_unit: SampleUnit::Vertex,
            bvh: Arc::new(OnceLock::new()),
        })
    }

    /// Build a render-only triangle mesh without a principal frame. With a non-empty index
    /// buffer, authored normals are kept and smoothed normals are written only when no vertex
    /// has a usable normal, meaning a finite normal whose squared length is above `f32::EPSILON`.
    ///
    /// # Errors
    /// Same shape errors as [`Mesh::new`].
    pub fn new_for_preview(
        name: Option<String>,
        mut vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        Self::validate_shape(&vertices, &indices)?;
        if !indices.is_empty() {
            normals::fill_absent_normals(&mut vertices, &indices);
        }
        let summary = VertexSummary::of(&vertices);
        Ok(Self {
            name,
            vertices,
            indices,
            has_vertex_colors: summary.has_vertex_colors,
            has_uvs: summary.has_uvs,
            uvs_declared: false,
            kind: MeshKind::TriangleMesh,
            mm_per_unit: 1.0,
            texture: None,
            cached_bbox: summary.bbox,
            cached_principal_frame: Arc::new(OnceLock::from(None)),
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            sample_unit: SampleUnit::Vertex,
            bvh: Arc::new(OnceLock::new()),
        })
    }

    fn validate_shape(vertices: &[Vertex], indices: &[u32]) -> Result<(), CoreError> {
        if !indices.len().is_multiple_of(3) {
            return Err(CoreError::IndexCountNotMultipleOfThree {
                index_count: indices.len(),
            });
        }
        let vertex_count = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
        if let Some((i, bad)) = indices
            .par_iter()
            .enumerate()
            .find_first(|&(_, &v)| v >= vertex_count)
        {
            return Err(CoreError::IndexOutOfRange {
                at_index: i,
                value: *bad,
                vertex_count,
            });
        }
        Ok(())
    }

    /// Copy restated in millimeters, with fresh ids: every position multiplied by `factor`, and
    /// normals of positions that coincide at that size joined. Colors, UVs, the UV flag and the
    /// texture stay as they are. `None` when `factor` is not positive and finite or a scaled
    /// position is not finite.
    #[must_use]
    pub fn in_millimeters(&self, factor: f32) -> Option<Self> {
        if !factor.is_finite() || factor <= 0.0 {
            return None;
        }
        let mut vertices: Vec<Vertex> = self
            .vertices
            .iter()
            .map(|vertex| Vertex {
                position: vertex.position.map(|value| value * factor),
                ..*vertex
            })
            .collect();
        if vertices
            .iter()
            .any(|vertex| !Vec3::from_array(vertex.position).is_finite())
        {
            return None;
        }
        // Positions read in a finer unit were joined at too short a distance.
        let joined_finer = (self.mm_per_unit / factor).to_bits() != 1.0_f32.to_bits();
        if joined_finer && !self.indices.is_empty() {
            normals::smooth_duplicate_position_normals(&mut vertices, 1.0);
        }
        let cached_bbox = VertexSummary::of(&vertices).bbox;
        Some(Self {
            name: self.name.clone(),
            vertices,
            indices: self.indices.clone(),
            has_vertex_colors: self.has_vertex_colors,
            has_uvs: self.has_uvs,
            uvs_declared: self.uvs_declared,
            kind: self.kind,
            mm_per_unit: 1.0,
            texture: self.texture.clone(),
            cached_bbox,
            cached_principal_frame: Arc::new(OnceLock::from(self.principal_frame_cached().map(
                |frame| PrincipalFrame {
                    centroid: frame.centroid * factor,
                    axes: frame.axes,
                },
            ))),
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            sample_unit: SampleUnit::Vertex,
            bvh: Arc::new(OnceLock::new()),
        })
    }

    /// Optional name supplied by the source.
    #[inline]
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// All vertices, in upload order.
    #[inline]
    #[must_use]
    pub fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    /// Triangle indices, three per triangle.
    #[inline]
    #[must_use]
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    /// Number of complete triangles.
    #[inline]
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// True when any vertex color differs from opaque white.
    #[inline]
    #[must_use]
    pub fn has_vertex_colors(&self) -> bool {
        self.has_vertex_colors
    }

    /// True when any vertex has a UV, or the source declares a UV channel.
    #[inline]
    #[must_use]
    pub fn has_uvs(&self) -> bool {
        self.has_uvs
    }

    /// Keep the UV channel `source` declares, whatever values survived the edit. A channel only
    /// found by its non-zero coordinates goes with them.
    #[inline]
    pub fn inherit_uv_channel(&mut self, source: &Self) {
        if source.uvs_declared {
            self.declare_uvs();
        }
    }

    /// Mark the mesh as carrying texture coordinates, even all-zero ones.
    pub(crate) fn declare_uvs(&mut self) {
        self.uvs_declared = true;
        self.has_uvs = true;
    }

    /// Attached texture, if one was set.
    #[inline]
    #[must_use]
    pub fn texture(&self) -> Option<&MeshTexture> {
        self.texture.as_ref()
    }

    /// Attach a texture and mint a new topology id.
    #[inline]
    pub fn set_texture(&mut self, texture: MeshTexture) {
        self.texture = Some(texture);
        self.topology_id = next_mesh_topology_id();
    }

    /// Remove the texture and mint a new topology id when one was present.
    #[inline]
    pub fn clear_texture(&mut self) {
        if self.texture.take().is_some() {
            self.topology_id = next_mesh_topology_id();
        }
    }

    /// GPU-upload token; changes when the texture or topology changes.
    #[inline]
    #[must_use]
    pub fn topology_id(&self) -> u64 {
        self.topology_id
    }

    /// Identity token for the vertex positions and indices; clones share it, and geometry rebuilds
    /// and sculpt snapshots mint a new one.
    #[inline]
    #[must_use]
    pub fn geometry_id(&self) -> u64 {
        self.geometry_id
    }

    /// Geometry kind this mesh was built as.
    #[inline]
    #[must_use]
    pub fn kind(&self) -> MeshKind {
        self.kind
    }

    /// True for a point cloud with no triangle indices.
    #[inline]
    #[must_use]
    pub fn is_point_cloud(&self) -> bool {
        self.kind == MeshKind::PointCloud
    }

    /// Enclosing box computed from vertices without reading or filling the cache.
    #[must_use]
    pub fn bbox_uncached(&self) -> Aabb {
        bbox_of_vertices(&self.vertices)
    }

    /// Enclosing box of the vertex positions; constructors fill the cache, cold sculpt snapshots
    /// compute it on first call, and clones share the cached value.
    #[inline]
    #[must_use]
    pub fn bbox(&self) -> Aabb {
        *self.cached_bbox.get_or_init(|| self.bbox_uncached())
    }

    /// True if the mesh carries a texture or non-default vertex colors.
    #[inline]
    #[must_use]
    pub fn carries_color_data(&self) -> bool {
        self.texture.is_some() || self.has_vertex_colors
    }

    /// True when the enclosing box cache holds a value.
    #[inline]
    #[must_use]
    pub fn bbox_is_cached(&self) -> bool {
        self.cached_bbox.get().is_some()
    }

    /// Whether per-vertex sampling must run over triangle corners to give what the unwelded
    /// soup of the same triangles gives.
    #[must_use]
    pub fn corners_are_samples(&self) -> bool {
        self.sample_unit == SampleUnit::Corner
    }

    /// Cached centroid and principal axes; `None` for degenerate input or preview. A mesh built
    /// with its authored normals computes them on the first call.
    #[inline]
    #[must_use]
    pub fn principal_frame_cached(&self) -> Option<PrincipalFrame> {
        *self
            .cached_principal_frame
            .get_or_init(|| principal_frame_of_vertices(&self.vertices))
    }
}

struct VertexSummary {
    has_vertex_colors: bool,
    has_uvs: bool,
    bbox: Arc<OnceLock<Aabb>>,
}

impl VertexSummary {
    fn of(vertices: &[Vertex]) -> Self {
        // One pass: a dense scan's rows do not fit the caches, so each pass reads memory again.
        let (has_vertex_colors, has_uvs, bbox) = vertices
            .par_chunks(1 << 16)
            .map(|block| {
                (
                    block.iter().any(|v| v.color != [255, 255, 255, 255]),
                    block.iter().any(|v| v.uv != [0.0, 0.0]),
                    Aabb::enclose_points(block.iter().map(|v| Vec3::from_array(v.position))),
                )
            })
            .reduce(
                || (false, false, Aabb::EMPTY),
                |a, b| (a.0 || b.0, a.1 || b.1, Aabb::enclose_box(a.2, b.2)),
            );
        Self {
            has_vertex_colors,
            has_uvs,
            bbox: Arc::new(OnceLock::from(bbox)),
        }
    }
}

fn bbox_of_vertices(vertices: &[Vertex]) -> Aabb {
    vertices
        .par_chunks(1 << 16)
        .map(|block| Aabb::enclose_points(block.iter().map(|v| Vec3::from_array(v.position))))
        .reduce(|| Aabb::EMPTY, Aabb::enclose_box)
}

fn principal_frame_of_vertices(vertices: &[Vertex]) -> Option<PrincipalFrame> {
    principal_axis::principal_frame_of(vertices, |v| Vec3::from_array(v.position))
}

fn next_mesh_topology_id() -> u64 {
    NEXT_MESH_TOPOLOGY_ID.fetch_add(1, Ordering::Relaxed)
}

fn next_mesh_geometry_id() -> u64 {
    NEXT_MESH_GEOMETRY_ID.fetch_add(1, Ordering::Relaxed)
}
