//! Mesh data model: vertices, triangle indices, an optional texture, and the
//! bounds, principal frame and lazily built picking tree cached with them.
//!
//! File parsing, GPU upload and rendering live in other crates. Triangle meshes
//! built through [`Mesh::new`] get absent normals filled and, when every normal is
//! usable, a mostly flat facet field on a large mesh smoothed in `normals`; point
//! clouds keep the normals they arrived with.

mod builder;
mod bvh;
mod memory;
mod normals;
mod pick;
mod principal_axis;
mod sculpt;
mod texture;
mod vertex;

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use glam::Vec3;

use crate::bbox::Aabb;
use crate::error::CoreError;

use bvh::TriangleBvh;

pub use occluview_geometry::accumulate_smooth_normals;

pub use builder::MeshBuilder;
pub use principal_axis::PrincipalFrame;
pub use texture::MeshTexture;
pub use vertex::Vertex;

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
    /// Triangles addressed by three indices each.
    #[default]
    TriangleMesh,
    /// Unconnected points with an empty index buffer.
    PointCloud,
}

/// A ray query against a live sculpt snapshot; the BVH is owned by [`Mesh`].
#[derive(Clone, Copy, Debug)]
pub struct LiveRayPick<'a> {
    /// Snapshot positions, at least as many as the mesh holds.
    pub vertices: &'a [Vertex],
    /// Ascending, deduplicated triangle indices whose live bounds are checked
    /// separately; the tree skips them by binary search, so the order is required.
    pub dirty_triangles: &'a [usize],
    /// Live topology when it changed; `None` uses the mesh's indices.
    pub indices: Option<&'a [u32]>,
    /// Ray origin in mesh-local coordinates.
    pub origin: Vec3,
    /// Ray direction in mesh-local coordinates, normalized internally.
    pub direction: Vec3,
}

impl<'a> LiveRayPick<'a> {
    /// Build a pick that uses the mesh's cached indices.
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

/// Triangle mesh or point cloud with cached bounds and principal frame, plus a lazy picking tree.
#[derive(Clone, Debug)]
pub struct Mesh {
    name: Option<String>,
    vertices: Vec<Vertex>,
    /// Indices into `vertices`; length is a multiple of 3.
    indices: Vec<u32>,
    has_vertex_colors: bool,
    /// True when any vertex has a nonzero texture coordinate, or the builder was
    /// told the source declares a UV channel (even an all-zero one).
    has_uvs: bool,
    kind: MeshKind,
    texture: Option<MeshTexture>,
    /// Computed once and shared with clones.
    cached_bbox: Arc<OnceLock<Aabb>>,
    cached_principal_frame: Option<PrincipalFrame>,
    topology_id: u64,
    geometry_id: u64,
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
            kind: MeshKind::default(),
            texture: None,
            cached_bbox: Arc::new(OnceLock::from(Aabb::EMPTY)),
            cached_principal_frame: None,
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            bvh: Arc::new(OnceLock::new()),
        }
    }

    /// Point cloud from vertices alone, with bounds and principal frame precomputed.
    #[must_use]
    pub fn point_cloud(name: Option<String>, vertices: Vec<Vertex>) -> Self {
        let summary = VertexSummary::of(&vertices);
        let cached_principal_frame =
            principal_axis::principal_frame(vertices.iter().map(|v| Vec3::from_array(v.position)));
        Self {
            name,
            vertices,
            indices: Vec::new(),
            has_vertex_colors: summary.has_vertex_colors,
            has_uvs: summary.has_uvs,
            kind: MeshKind::PointCloud,
            texture: None,
            cached_bbox: summary.bbox,
            cached_principal_frame,
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            bvh: Arc::new(OnceLock::new()),
        }
    }

    /// Build an editable triangle mesh. When the index list is non-empty, normals
    /// are repaired for editing: absent ones are filled, usable ones normalized and
    /// coincident ones averaged. When every normal is usable, a mostly flat facet
    /// field on a mesh above 100 vertices is smoothed.
    ///
    /// # Errors
    /// [`CoreError::IndexCountNotMultipleOfThree`] when the index count is not a
    /// multiple of three, [`CoreError::IndexOutOfRange`] when an index is not
    /// below `vertices.len()`.
    pub fn new(
        name: Option<String>,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        Self::new_with_normal_policy(name, vertices, indices, MeshNormalPolicy::RepairForEditing)
    }

    /// Build a triangle mesh and keep every authored normal as supplied.
    ///
    /// Validates shape like [`Mesh::new`] but skips all normal repair.
    ///
    /// # Errors
    /// Same shape errors as [`Mesh::new`].
    pub fn new_preserving_sculpt_normals(
        name: Option<String>,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        Self::new_with_normal_policy(name, vertices, indices, MeshNormalPolicy::PreserveAuthored)
    }

    fn new_with_normal_policy(
        name: Option<String>,
        mut vertices: Vec<Vertex>,
        indices: Vec<u32>,
        normal_policy: MeshNormalPolicy,
    ) -> Result<Self, CoreError> {
        Self::validate_shape(&vertices, &indices)?;
        if !indices.is_empty() && matches!(normal_policy, MeshNormalPolicy::RepairForEditing) {
            normals::repair_missing_normals(&mut vertices, &indices);
        }
        let summary = VertexSummary::of(&vertices);
        let cached_principal_frame =
            principal_axis::principal_frame(vertices.iter().map(|v| Vec3::from_array(v.position)));
        Ok(Self {
            name,
            vertices,
            indices,
            has_vertex_colors: summary.has_vertex_colors,
            has_uvs: summary.has_uvs,
            kind: MeshKind::TriangleMesh,
            texture: None,
            cached_bbox: summary.bbox,
            cached_principal_frame,
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            bvh: Arc::new(OnceLock::new()),
        })
    }

    /// Build a render-only triangle mesh: no principal frame is computed, and
    /// normals are kept as authored unless the index list is non-empty and no
    /// vertex has a usable normal.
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
            kind: MeshKind::TriangleMesh,
            texture: None,
            cached_bbox: summary.bbox,
            cached_principal_frame: None,
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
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
        if let Some((i, bad)) = indices.iter().enumerate().find(|(_, &v)| v >= vertex_count) {
            return Err(CoreError::IndexOutOfRange {
                at_index: i,
                value: *bad,
                vertex_count,
            });
        }
        Ok(())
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

    /// True when any vertex has a nonzero texture coordinate, or the builder was
    /// told the source declares a UV channel (even an all-zero one).
    #[inline]
    #[must_use]
    pub fn has_uvs(&self) -> bool {
        self.has_uvs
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

    /// GPU-upload token. A clone keeps it and the vertex-only sculpt constructors
    /// keep it; attaching or removing a texture, or building a mesh with new
    /// indices, mints a new one.
    #[inline]
    #[must_use]
    pub fn topology_id(&self) -> u64 {
        self.topology_id
    }

    /// Identity of the vertex positions and indices. A clone keeps it; every
    /// sculpt constructor that takes new vertices or indices mints a new one.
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
        Aabb::enclose_points(self.vertices.iter().map(|v| Vec3::from_array(v.position)))
    }

    /// Alias of [`Mesh::bbox`]: computes the box on first use and shares it with clones.
    #[must_use]
    pub fn bbox_cached(&self) -> Aabb {
        self.bbox()
    }

    /// Enclosing box, computed once and shared with clones.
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

    /// True once the enclosing box has been computed.
    #[inline]
    #[must_use]
    pub fn bbox_is_cached(&self) -> bool {
        self.cached_bbox.get().is_some()
    }

    /// Cached centroid and principal axes; `None` for degenerate input or preview.
    #[inline]
    #[must_use]
    pub fn principal_frame_cached(&self) -> Option<PrincipalFrame> {
        self.cached_principal_frame
    }
}

struct VertexSummary {
    has_vertex_colors: bool,
    has_uvs: bool,
    bbox: Arc<OnceLock<Aabb>>,
}

impl VertexSummary {
    fn of(vertices: &[Vertex]) -> Self {
        Self {
            has_vertex_colors: vertices.iter().any(|v| v.color != [255, 255, 255, 255]),
            has_uvs: vertices.iter().any(|v| v.uv != [0.0, 0.0]),
            bbox: Arc::new(OnceLock::from(Aabb::enclose_points(
                vertices.iter().map(|v| Vec3::from_array(v.position)),
            ))),
        }
    }
}

fn next_mesh_topology_id() -> u64 {
    NEXT_MESH_TOPOLOGY_ID.fetch_add(1, Ordering::Relaxed)
}

fn next_mesh_geometry_id() -> u64 {
    NEXT_MESH_GEOMETRY_ID.fetch_add(1, Ordering::Relaxed)
}
