//! The mesh data model.
//!
//! A [`Mesh`] is the unit of geometry flowing from a format loader, through the
//! scene graph, into the renderer. It is GPU-API- and I/O-agnostic: the renderer
//! owns the GPU buffers, formats owns the readers and writers, and this model
//! provides byte estimates for the storage layout they share.
//!
//! Vertices store position, normal, texture coordinates and an RGBA color, with
//! 32-bit triangle indices; a missing channel reads as its sentinel (white, zero).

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

/// Whether a [`Mesh`] carries triangle connectivity or is just a point cloud.
///
/// A point cloud has empty `indices` and is drawn as a point list.
/// [`Mesh::empty`] is a triangle mesh with no triangles.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum MeshKind {
    /// Triangle mesh: `indices` is a triangle list, possibly empty.
    #[default]
    TriangleMesh,
    /// Point cloud: `indices` is empty; each vertex is drawn as a point.
    PointCloud,
}

/// A mesh-local ray query against a live sculpt snapshot. The cached BVH is
/// still owned by [`Mesh`]; this value groups the live vertex view and the
/// triangles whose bounds may have moved since that tree was built.
#[derive(Clone, Copy, Debug)]
pub struct LiveRayPick<'a> {
    /// Current vertex positions. The live topology may append rows.
    pub vertices: &'a [Vertex],
    /// Triangle indices whose live bounds must be checked directly, sorted
    /// and deduplicated.
    pub dirty_triangles: &'a [usize],
    /// Current dense index prefix when the topology changed during the stroke.
    /// `None` keeps the mesh's original indices.
    pub indices: Option<&'a [u32]>,
    /// Ray origin in mesh-local coordinates.
    pub origin: Vec3,
    /// Ray direction in mesh-local coordinates.
    pub direction: Vec3,
}

impl<'a> LiveRayPick<'a> {
    /// Construct a live ray query without copying the sculpt snapshot.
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

    /// Use a live topology while the cached tree continues to cover unchanged
    /// face slots from the source mesh.
    #[must_use]
    pub const fn with_indices(mut self, indices: &'a [u32]) -> Self {
        self.indices = Some(indices);
        self
    }
}

/// A triangle mesh, the central geometry type.
#[derive(Clone, Debug)]
pub struct Mesh {
    name: Option<String>,
    vertices: Vec<Vertex>,
    /// Triangle indices into `vertices`. Length must be a multiple of 3.
    indices: Vec<u32>,
    /// True if any vertex carries a non-default color.
    has_vertex_colors: bool,
    /// True when the source supplies UVs. Constructors set it from non-zero UV
    /// coordinates; [`MeshBuilder::mark_texture_coordinates`] declares an
    /// all-zero channel.
    has_uvs: bool,
    /// Whether this is a triangle mesh or a point cloud.
    kind: MeshKind,
    /// Decoded texture image, if the source file provided one (glTF
    /// `image`/`texture`). `None` for plain STL / untextured meshes.
    texture: Option<MeshTexture>,
    /// Bounding box, computed at most once and shared with every clone.
    ///
    /// A cell rather than a field, so filling it takes `&self`. Geometry is
    /// immutable and the mesh itself is shared behind an `Arc`, so a caller
    /// that only wants the box must not have to be the sole owner to fill it.
    /// Geometry-changing constructors mint a fresh empty cell.
    cached_bbox: Arc<OnceLock<Aabb>>,
    /// Cached principal-axis frame (centroid + orthonormal axes). Computed by
    /// every vertex-taking constructor except [`Mesh::new_for_preview`]; undo
    /// snapshots carry the source frame.
    cached_principal_frame: Option<PrincipalFrame>,
    /// Stable identity for the GPU-uploaded geometry/texture payload. Preserved
    /// by [`Mesh::with_sculpted_vertices`] so a renderer that streamed new
    /// positions out-of-band does not re-upload.
    topology_id: u64,
    /// Identity of the geometric content (positions/indices). Unlike
    /// `topology_id`, this changes on [`Mesh::with_sculpted_vertices`], so
    /// caches that precompute from geometry (e.g. the bridge-split prepared
    /// solid) can tell a sculpted mesh from its pre-sculpt self even though the
    /// GPU-buffer token stays frozen.
    geometry_id: u64,
    /// Lazily-built ray-pick acceleration structure (see
    /// [`Mesh::pick_ray_local`]). Shared across clones (same geometry → same
    /// tree); geometry-changing constructors mint a fresh empty cell. `Arc` so
    /// a material-only clone reuses the built tree instead of dropping it.
    bvh: Arc<OnceLock<TriangleBvh>>,
}

impl Mesh {
    /// An empty mesh: no vertices, no triangles.
    ///
    /// Cheap to construct; used as a placeholder.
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

    /// Construct a point cloud from vertices only (no indices). Sets
    /// [`MeshKind::PointCloud`].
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

    /// Construct from parts. Validates the index range.
    ///
    /// # Errors
    /// - [`CoreError::IndexOutOfRange`] if any index exceeds the vertex count.
    /// - [`CoreError::IndexCountNotMultipleOfThree`] if `indices.len() % 3 != 0`.
    pub fn new(
        name: Option<String>,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
    ) -> Result<Self, CoreError> {
        Self::new_with_normal_policy(name, vertices, indices, MeshNormalPolicy::RepairForEditing)
    }

    /// Rebuild a committed sculpt snapshot without rewriting the kernel's
    /// authored normals.
    ///
    /// Same validation and caches as [`Mesh::new`]; only normal repair differs.
    ///
    /// # Errors
    /// - [`CoreError::IndexOutOfRange`] if any index exceeds the vertex count.
    /// - [`CoreError::IndexCountNotMultipleOfThree`] if `indices.len() % 3 != 0`.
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

    /// Build a mesh for an image rather than for editing.
    ///
    /// Keeps the normals the file wrote and fills them only when no vertex has a
    /// usable one; derives no principal frame (no image path reads one). Cheaper
    /// than [`Mesh::new`], which repairs normals and computes the frame.
    ///
    /// # Errors
    /// The same shape errors as [`Mesh::new`].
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

    /// Optional human-readable name (e.g. file stem, "upper arch").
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

    /// Triangle indices (every 3 = one triangle).
    #[inline]
    #[must_use]
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    /// Number of triangles.
    #[inline]
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// True if any vertex carries a non-default color.
    #[inline]
    #[must_use]
    pub fn has_vertex_colors(&self) -> bool {
        self.has_vertex_colors
    }

    /// True when the source supplies texture coordinates, including an all-zero
    /// channel declared through [`MeshBuilder::mark_texture_coordinates`].
    /// Constructors derive the flag from non-zero UVs.
    #[inline]
    #[must_use]
    pub fn has_uvs(&self) -> bool {
        self.has_uvs
    }

    /// The decoded texture image, if the source file provided one.
    #[inline]
    #[must_use]
    pub fn texture(&self) -> Option<&MeshTexture> {
        self.texture.as_ref()
    }

    /// Attach a decoded texture image (e.g. from a glTF `image`). Used by
    /// loaders after constructing the mesh.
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

    /// Stable identity for the GPU-uploaded mesh payload.
    ///
    /// Cloning a mesh preserves this value so material-only scene edits can
    /// reuse prepared GPU buffers. A new mesh, or a change to its texture,
    /// gets a fresh value so renderers know to rebuild uploads.
    #[inline]
    #[must_use]
    pub fn topology_id(&self) -> u64 {
        self.topology_id
    }

    /// Stable identity for the geometric content (positions/indices), fresh on
    /// every construction and on [`Mesh::with_sculpted_vertices`], unlike
    /// [`Mesh::topology_id`], which a sculpt commit holds frozen. Content-derived
    /// caches (the bridge-split prepared solid) key on this so a sculpted mesh is
    /// never mistaken for its pre-sculpt self.
    #[inline]
    #[must_use]
    pub fn geometry_id(&self) -> u64 {
        self.geometry_id
    }

    /// Whether this is a triangle mesh or a point cloud.
    #[inline]
    #[must_use]
    pub fn kind(&self) -> MeshKind {
        self.kind
    }

    /// True if this geometry has no triangle connectivity (point cloud).
    #[inline]
    #[must_use]
    pub fn is_point_cloud(&self) -> bool {
        self.kind == MeshKind::PointCloud
    }

    /// Bounding box computed fresh from vertices, **without** touching the
    /// cache. Used by scene-level composition (which folds many meshes' boxes
    /// without wanting to mutate each one).
    #[must_use]
    pub fn bbox_uncached(&self) -> Aabb {
        Aabb::enclose_points(self.vertices.iter().map(|v| Vec3::from_array(v.position)))
    }

    /// Axis-aligned bounding box from the constructor-time cache.
    ///
    /// This is the read-only fast path used by scene composition. Mesh geometry
    /// is immutable after construction, so the cached box remains valid.
    #[must_use]
    pub fn bbox_cached(&self) -> Aabb {
        self.bbox()
    }

    /// Axis-aligned bounding box, computed at most once.
    ///
    /// Takes `&self`: the cell is shared with every clone, so whoever asks
    /// first pays the walk and everyone after that reads it -- including
    /// callers holding the mesh behind an `Arc`, which cannot take it
    /// mutably without copying the geometry.
    #[inline]
    #[must_use]
    pub fn bbox(&self) -> Aabb {
        *self.cached_bbox.get_or_init(|| self.bbox_uncached())
    }

    /// True if this mesh carries scan color or texture data: a decoded texture
    /// image, or non-default per-vertex colors. Display logic defers to that
    /// data instead of a neutral/default tint.
    #[inline]
    #[must_use]
    pub fn carries_color_data(&self) -> bool {
        self.texture.is_some() || self.has_vertex_colors
    }

    /// Whether [`Mesh::bbox`] can answer without walking the vertices.
    /// Non-blocking, like [`Mesh::bvh_is_ready`].
    #[inline]
    #[must_use]
    pub fn bbox_is_cached(&self) -> bool {
        self.cached_bbox.get().is_some()
    }

    /// The mesh's cached principal frame: centroid plus orthonormal axes sorted
    /// by descending variance. A stable, per-mesh signal: `axes[0]` is an arch's
    /// mesiodistal direction, unaffected by cursor position or local bumps, and
    /// the projected centroid-to-surface direction rotates smoothly around the arch.
    ///
    /// `None` for fewer than three finite points, a flat or coincident spread, an
    /// axis that will not normalize, or [`Mesh::new_for_preview`]. A sculpt
    /// snapshot carries the source frame; geometry is immutable, so the cache
    /// stays valid.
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
