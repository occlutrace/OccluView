//! The mesh data model.
//!
//! A [`Mesh`] is the unit of geometry flowing from loaders, through the scene
//! graph, into the renderer. It is GPU-API and I/O agnostic: the renderer owns
//! GPU buffers and `formats` owns readers and writers. Missing vertex channels
//! read as their sentinel; parsing and upload live elsewhere.

mod builder;
mod bvh;
mod memory;
mod normals;
pub use occluview_geometry::accumulate_smooth_normals;
mod pick;
mod principal_axis;
mod sculpt;
mod texture;
mod vertex;

#[cfg(test)]
mod tests;

use crate::bbox::Aabb;
use crate::error::CoreError;
use bvh::TriangleBvh;
use glam::Vec3;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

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

/// Whether a [`Mesh`] carries triangle connectivity or is a point cloud.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum MeshKind {
    #[default]
    TriangleMesh,
    PointCloud,
}

/// A mesh-local ray query against a live sculpt snapshot. The cached BVH is
/// owned by [`Mesh`].
#[derive(Clone, Copy, Debug)]
pub struct LiveRayPick<'a> {
    pub vertices: &'a [Vertex],
    /// Triangles whose live bounds must be checked directly; sorted, deduplicated.
    pub dirty_triangles: &'a [usize],
    /// Dense index prefix when topology changed; `None` uses the mesh's indices.
    pub indices: Option<&'a [u32]>,
    pub origin: Vec3,
    pub direction: Vec3,
}

impl<'a> LiveRayPick<'a> {
    /// A live ray query borrowing the sculpt snapshot.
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

#[derive(Clone, Debug)]
pub struct Mesh {
    name: Option<String>,
    vertices: Vec<Vertex>,
    /// Triangle indices into `vertices`. Length must be a multiple of 3.
    indices: Vec<u32>,
    has_vertex_colors: bool,
    /// True when the source supplies UVs, including a declared all-zero channel.
    has_uvs: bool,
    kind: MeshKind,
    /// Decoded source texture, if the file provided one.
    texture: Option<MeshTexture>,
    /// Bounding box, computed at most once and shared with every clone.
    cached_bbox: Arc<OnceLock<Aabb>>,
    /// Principal-axis frame; `None` for [`Mesh::new_for_preview`].
    cached_principal_frame: Option<PrincipalFrame>,
    /// GPU-upload token; preserved by [`Mesh::with_sculpted_vertices`].
    topology_id: u64,
    /// Identity of positions and indices; changes on sculpt, unlike `topology_id`.
    geometry_id: u64,
    /// Lazily built ray-pick tree, shared across clones of the same geometry.
    bvh: Arc<OnceLock<TriangleBvh>>,
}

impl Mesh {
    /// An empty mesh: no vertices, no triangles.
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

    /// Point cloud from vertices only; sets [`MeshKind::PointCloud`].
    #[must_use]
    pub fn point_cloud(name: Option<String>, vertices: Vec<Vertex>) -> Self {
        let has_vertex_colors = vertices.iter().any(|v| v.color != [255, 255, 255, 255]);
        let has_uvs = vertices.iter().any(|v| v.uv != [0.0, 0.0]);
        let cached_bbox = Arc::new(OnceLock::from(Aabb::enclose_points(
            vertices.iter().map(|v| Vec3::from_array(v.position)),
        )));
        let cached_principal_frame =
            principal_axis::principal_frame(vertices.iter().map(|v| Vec3::from_array(v.position)));
        Self {
            name,
            vertices,
            indices: Vec::new(),
            has_vertex_colors,
            has_uvs,
            kind: MeshKind::PointCloud,
            texture: None,
            cached_bbox,
            cached_principal_frame,
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            bvh: Arc::new(OnceLock::new()),
        }
    }

    /// Construct from parts.
    ///
    /// # Errors
    /// Index out of range, or index count not a multiple of three.
    pub fn new(
        name: Option<String>,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        Self::new_with_normal_policy(name, vertices, indices, MeshNormalPolicy::RepairForEditing)
    }

    /// Rebuild a sculpt snapshot without rewriting authored normals.
    ///
    /// # Errors
    /// Same as [`Mesh::new`].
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
        let has_vertex_colors = vertices.iter().any(|v| v.color != [255, 255, 255, 255]);
        let has_uvs = vertices.iter().any(|v| v.uv != [0.0, 0.0]);
        let cached_bbox = Arc::new(OnceLock::from(Aabb::enclose_points(
            vertices.iter().map(|v| Vec3::from_array(v.position)),
        )));
        let cached_principal_frame =
            principal_axis::principal_frame(vertices.iter().map(|v| Vec3::from_array(v.position)));
        Ok(Self {
            name,
            vertices,
            indices,
            has_vertex_colors,
            has_uvs,
            kind: MeshKind::TriangleMesh,
            texture: None,
            cached_bbox,
            cached_principal_frame,
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            bvh: Arc::new(OnceLock::new()),
        })
    }

    /// Build a mesh for an image rather than for editing. Keeps authored normals
    /// and derives no principal frame.
    ///
    /// # Errors
    /// Same as [`Mesh::new`].
    pub fn new_for_preview(
        name: Option<String>,
        mut vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        Self::validate_shape(&vertices, &indices)?;
        if !indices.is_empty() {
            normals::fill_absent_normals(&mut vertices, &indices);
        }
        let has_vertex_colors = vertices.iter().any(|v| v.color != [255, 255, 255, 255]);
        let has_uvs = vertices.iter().any(|v| v.uv != [0.0, 0.0]);
        let cached_bbox = Arc::new(OnceLock::from(Aabb::enclose_points(
            vertices.iter().map(|v| Vec3::from_array(v.position)),
        )));
        Ok(Self {
            name,
            vertices,
            indices,
            has_vertex_colors,
            has_uvs,
            kind: MeshKind::TriangleMesh,
            texture: None,
            cached_bbox,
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

    #[inline]
    #[must_use]
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    #[inline]
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    #[inline]
    #[must_use]
    pub fn has_vertex_colors(&self) -> bool {
        self.has_vertex_colors
    }

    /// True when the source supplies UVs, including a declared all-zero channel.
    #[inline]
    #[must_use]
    pub fn has_uvs(&self) -> bool {
        self.has_uvs
    }

    #[inline]
    #[must_use]
    pub fn texture(&self) -> Option<&MeshTexture> {
        self.texture.as_ref()
    }

    /// Attach a decoded texture image.
    #[inline]
    pub fn set_texture(&mut self, texture: MeshTexture) {
        self.texture = Some(texture);
        self.topology_id = next_mesh_topology_id();
    }

    /// Drop the decoded texture image, keeping the geometry and coordinates.
    #[inline]
    pub fn clear_texture(&mut self) {
        if self.texture.take().is_some() {
            self.topology_id = next_mesh_topology_id();
        }
    }

    /// GPU-upload token: cloning preserves it, a texture change mints a new one.
    #[inline]
    #[must_use]
    pub fn topology_id(&self) -> u64 {
        self.topology_id
    }

    /// Identity of the geometric content; changes on [`Mesh::with_sculpted_vertices`],
    /// unlike [`Mesh::topology_id`].
    #[inline]
    #[must_use]
    pub fn geometry_id(&self) -> u64 {
        self.geometry_id
    }

    #[inline]
    #[must_use]
    pub fn kind(&self) -> MeshKind {
        self.kind
    }

    #[inline]
    #[must_use]
    pub fn is_point_cloud(&self) -> bool {
        self.kind == MeshKind::PointCloud
    }

    /// Bounding box from the vertices, without touching the cache.
    #[must_use]
    pub fn bbox_uncached(&self) -> Aabb {
        Aabb::enclose_points(self.vertices.iter().map(|v| Vec3::from_array(v.position)))
    }

    /// Cached bounding box, no vertex walk.
    #[must_use]
    pub fn bbox_cached(&self) -> Aabb {
        self.bbox()
    }

    /// Bounding box, computed at most once and shared across clones.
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

    /// Whether [`Mesh::bbox`] can answer without walking the vertices.
    #[inline]
    #[must_use]
    pub fn bbox_is_cached(&self) -> bool {
        self.cached_bbox.get().is_some()
    }

    /// Cached principal frame: centroid plus orthonormal axes by descending
    /// variance. `None` for a degenerate spread or [`Mesh::new_for_preview`].
    #[inline]
    #[must_use]
    pub fn principal_frame_cached(&self) -> Option<PrincipalFrame> {
        self.cached_principal_frame
    }
}

pub(super) fn next_mesh_topology_id() -> u64 {
    NEXT_MESH_TOPOLOGY_ID.fetch_add(1, Ordering::Relaxed)
}

fn next_mesh_geometry_id() -> u64 {
    NEXT_MESH_GEOMETRY_ID.fetch_add(1, Ordering::Relaxed)
}
