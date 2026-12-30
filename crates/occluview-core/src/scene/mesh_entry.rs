//! Scene mesh layer entries, display toggles, overlays and unit provenance.

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use glam::{Affine3A, Vec3};

use crate::Aabb;
use crate::mesh::Mesh;
use crate::units::{SourceUnit, UnitConfidence, UnitInterpretation};

use super::id::{SceneMeshId, next_scene_mesh_id};
use super::material::default_mesh_tint;

/// What a layer's per-vertex RGBA overlay means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayKind {
    /// A measured color map: replaces the material and skips the tint.
    #[default]
    Measured,
    /// Paint over the material: RGB is color, alpha is weight.
    Paint,
}

#[derive(Clone, Debug)]
struct MeshOverlay {
    kind: OverlayKind,
    colors: Arc<Vec<[u8; 4]>>,
}

/// Primary display toggles for a scene mesh layer.
#[derive(Clone, Debug)]
pub struct SceneMeshDisplay {
    /// Whether the layer is drawn.
    pub visible: bool,
    /// Draw triangle edges over the surface.
    pub wireframe: bool,
    /// Color back-facing triangles red as an orientation check.
    pub show_orientation: bool,
    material: SceneMeshMaterialDisplay,
}

/// Material display toggles for a scene mesh layer.
#[derive(Clone, Debug)]
pub struct SceneMeshMaterialDisplay {
    /// Whether vertex colors and textures may replace the neutral material.
    pub show_vertex_colors: bool,
    /// Sample the attached texture when `show_vertex_colors` is set.
    pub show_texture: bool,
}

impl Deref for SceneMeshDisplay {
    type Target = SceneMeshMaterialDisplay;

    fn deref(&self) -> &Self::Target {
        &self.material
    }
}

impl DerefMut for SceneMeshDisplay {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.material
    }
}

/// A mesh layer with its display state and import provenance.
#[derive(Clone)]
pub struct SceneMesh {
    id: SceneMeshId,
    /// Geometry; clones share the same allocation.
    pub mesh: Arc<Mesh>,
    /// Placement applied to the mesh geometry.
    pub transform: Affine3A,
    /// RGBA multiplier applied to the layer's base color; not clamped.
    pub tint: [f32; 4],
    /// Alpha multiplier; direct writes are not clamped.
    pub opacity: f32,
    display: SceneMeshDisplay,
    overlay: Option<MeshOverlay>,
    source_layer_id: Option<SceneMeshId>,
    import_units: UnitInterpretation,
    import_bbox: Option<Aabb>,
    ignored_material_color: bool,
}

impl Deref for SceneMesh {
    type Target = SceneMeshDisplay;

    fn deref(&self) -> &Self::Target {
        &self.display
    }
}

impl DerefMut for SceneMesh {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.display
    }
}

impl fmt::Debug for SceneMesh {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SceneMesh")
            .field("id", &self.id)
            .field("mesh", &self.mesh)
            .field("transform", &self.transform)
            .field("tint", &self.tint)
            .field("opacity", &self.opacity)
            .field("visible", &self.display.visible)
            .field("wireframe", &self.display.wireframe)
            .field("show_orientation", &self.display.show_orientation)
            .field(
                "show_vertex_colors",
                &self.display.material.show_vertex_colors,
            )
            .field("show_texture", &self.display.material.show_texture)
            .field("overlay", &self.overlay)
            .field("source_layer_id", &self.source_layer_id)
            .field("import_units", &self.import_units)
            .field("import_bbox", &self.import_bbox)
            .field("ignored_material_color", &self.ignored_material_color)
            .finish()
    }
}

impl SceneMesh {
    /// Create a layer with a new id and default display settings; tint follows the
    /// mesh color data and texture display starts on when the mesh carries a texture.
    #[inline]
    #[must_use]
    pub fn new(mesh: impl Into<Arc<Mesh>>) -> Self {
        let mesh = mesh.into();
        let tint = default_mesh_tint(&mesh);
        let show_texture = mesh.texture().is_some();
        Self {
            id: next_scene_mesh_id(),
            mesh,
            transform: Affine3A::IDENTITY,
            tint,
            opacity: 1.0,
            display: SceneMeshDisplay {
                visible: true,
                wireframe: false,
                show_orientation: false,
                material: SceneMeshMaterialDisplay {
                    show_vertex_colors: true,
                    show_texture,
                },
            },
            overlay: None,
            source_layer_id: None,
            import_units: UnitInterpretation::assumed_millimeters(),
            import_bbox: None,
            ignored_material_color: false,
        }
    }

    /// True for a visible mesh with at least one triangle that is not a point cloud.
    #[inline]
    #[must_use]
    pub fn is_visible_triangle_mesh(&self) -> bool {
        self.visible && !self.mesh.is_point_cloud() && self.mesh.triangle_count() > 0
    }

    /// Set the unit interpretation and capture the mesh bounds before scaling.
    #[inline]
    #[must_use]
    pub fn with_import_units(mut self, units: UnitInterpretation) -> Self {
        self.import_units = units;
        self.import_bbox = Some(self.mesh.bbox());
        self
    }

    /// Record whether the source file has a material color this layer does not show.
    #[inline]
    #[must_use]
    pub fn with_ignored_material_color(mut self, ignored: bool) -> Self {
        self.ignored_material_color = ignored;
        self
    }

    /// Whether the source file has a material color this layer does not show.
    #[inline]
    #[must_use]
    pub fn ignored_material_color(&self) -> bool {
        self.ignored_material_color
    }

    /// Returns the declared units and the scale applied to reach millimeters.
    #[inline]
    #[must_use]
    pub fn import_units(&self) -> UnitInterpretation {
        self.import_units
    }

    /// Bounds captured before unit scaling, falling back to the current mesh bounds.
    #[must_use]
    pub fn import_bbox(&self) -> Aabb {
        self.import_bbox.unwrap_or_else(|| self.mesh.bbox())
    }

    /// Copy what the import recorded about the file from `source`.
    #[must_use]
    pub fn with_import_provenance(mut self, source: &Self) -> Self {
        self.import_units = source.import_units;
        self.import_bbox = source.import_bbox;
        self.ignored_material_color = source.ignored_material_color;
        self
    }

    /// Confirm an explicit source unit for an `Ambiguous` or operator-confirmed layer,
    /// rewrite the mesh in millimeters and record the new scale; the placement stays, so
    /// every tool sees the same geometry as for a file saved in millimeters. Returns
    /// `false` for an assumed or certain layer, a unitless request, a stored scale that is
    /// not positive and finite, a repeated operator-confirmed scale, or a rescaled vertex
    /// that is not finite in the mesh or in the world; a `false` result leaves the layer
    /// untouched.
    #[must_use]
    pub fn confirm_import_units(&mut self, interpreted: SourceUnit) -> bool {
        if !matches!(
            self.import_units.confidence,
            UnitConfidence::Ambiguous | UnitConfidence::ConfirmedByOperator
        ) {
            return false;
        }
        let Some(scale_to_mm) = interpreted.millimeters_per_unit() else {
            return false;
        };
        let previous = self.import_units.scale_to_mm;
        if self.import_units.confidence == UnitConfidence::ConfirmedByOperator
            && previous.to_bits() == scale_to_mm.to_bits()
        {
            return false;
        }
        if !previous.is_finite() || previous <= 0.0 {
            return false;
        }
        if scale_to_mm.to_bits() != previous.to_bits() || !self.mesh.is_in_millimeters() {
            let Some(mesh) = self.mesh.in_millimeters(scale_to_mm / previous) else {
                return false;
            };
            if !world_corners_are_finite(&mesh, self.transform) {
                return false;
            }
            self.mesh = Arc::new(mesh);
        }
        self.import_units.scale_to_mm = scale_to_mm;
        self.import_units.confidence = UnitConfidence::ConfirmedByOperator;
        true
    }

    /// Replace the overlay colors and semantics, or clear both when `colors` is `None`.
    /// A present buffer is indexed by mesh vertex; its length is not checked here.
    #[inline]
    pub fn set_overlay(&mut self, kind: OverlayKind, colors: Option<Arc<Vec<[u8; 4]>>>) {
        self.overlay = colors.map(|colors| MeshOverlay { kind, colors });
    }

    /// Set overlay colors and return the layer.
    #[inline]
    #[must_use]
    pub fn with_overlay(mut self, kind: OverlayKind, colors: Option<Arc<Vec<[u8; 4]>>>) -> Self {
        self.set_overlay(kind, colors);
        self
    }

    /// Remove the overlay.
    #[inline]
    pub fn clear_overlay(&mut self) {
        self.overlay = None;
    }

    /// Overlay RGBA values, if an overlay is set.
    #[inline]
    #[must_use]
    pub fn overlay_colors(&self) -> Option<&Arc<Vec<[u8; 4]>>> {
        self.overlay.as_ref().map(|overlay| &overlay.colors)
    }

    /// Estimated mesh and overlay memory in bytes.
    #[must_use]
    pub fn estimated_memory_bytes(&self) -> u64 {
        let overlay_bytes = self
            .overlay_colors()
            .map_or(0, |colors| colors.capacity().saturating_mul(4));
        self.mesh
            .estimated_memory_bytes()
            .saturating_add(u64::try_from(overlay_bytes).unwrap_or(u64::MAX))
    }

    /// Overlay semantics, if an overlay is set.
    #[inline]
    #[must_use]
    pub fn overlay_kind(&self) -> Option<OverlayKind> {
        self.overlay.as_ref().map(|overlay| overlay.kind)
    }

    /// Stable identity assigned when the layer is created.
    #[inline]
    #[must_use]
    pub fn id(&self) -> SceneMeshId {
        self.id
    }

    /// Layer this one was derived from, if any.
    #[inline]
    #[must_use]
    pub fn source_layer_id(&self) -> Option<SceneMeshId> {
        self.source_layer_id
    }

    /// Identity for export; a top-level layer is its own source.
    #[inline]
    #[must_use]
    pub fn export_source_layer_id(&self) -> SceneMeshId {
        self.source_layer_id.unwrap_or(self.id)
    }

    /// Record the layer this one was derived from.
    #[inline]
    #[must_use]
    pub fn with_source_layer_id(mut self, source_layer_id: SceneMeshId) -> Self {
        self.source_layer_id = Some(source_layer_id);
        self
    }

    /// Replace the placement transform.
    #[inline]
    #[must_use]
    pub fn with_transform(mut self, t: Affine3A) -> Self {
        self.transform = t;
        self
    }

    /// Set the RGBA multiplier without clamping.
    #[inline]
    #[must_use]
    pub fn with_tint(mut self, tint: [f32; 4]) -> Self {
        self.tint = tint;
        self
    }

    /// Set opacity; values outside 0..1 are clamped.
    #[inline]
    #[must_use]
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    /// Set whether triangle edges are drawn over the surface.
    #[inline]
    #[must_use]
    pub fn with_wireframe(mut self, wireframe: bool) -> Self {
        self.wireframe = wireframe;
        self
    }

    /// Set whether per-vertex colors are drawn.
    #[inline]
    #[must_use]
    pub fn with_show_vertex_colors(mut self, show_vertex_colors: bool) -> Self {
        self.show_vertex_colors = show_vertex_colors;
        self
    }

    /// Set whether the attached texture is sampled.
    #[inline]
    #[must_use]
    pub fn with_show_texture(mut self, show_texture: bool) -> Self {
        self.show_texture = show_texture;
        self
    }

    /// Take the tint, opacity and display toggles of `other`; the overlay stays with the mesh.
    #[must_use]
    pub fn with_look_of(mut self, other: &Self) -> Self {
        self.tint = other.tint;
        self.opacity = other.opacity;
        self.display = other.display.clone();
        self
    }

    /// Return a copy with new geometry, keeping the layer id; the overlay is dropped.
    #[inline]
    #[must_use]
    pub fn with_mesh(&self, mesh: impl Into<Arc<Mesh>>) -> Self {
        Self {
            id: self.id,
            mesh: mesh.into(),
            transform: self.transform,
            tint: self.tint,
            opacity: self.opacity,
            display: self.display.clone(),
            // Dropped: the overlay is indexed by the vertices being replaced.
            overlay: None,
            source_layer_id: self.source_layer_id,
            import_units: self.import_units,
            import_bbox: self.import_bbox,
            ignored_material_color: self.ignored_material_color,
        }
    }
}

/// Whether every corner of the mesh box is finite after `placement`.
fn world_corners_are_finite(mesh: &Mesh, placement: Affine3A) -> bool {
    let bounds = mesh.bbox();
    mesh.vertices().is_empty()
        || [bounds.min.x, bounds.max.x].into_iter().all(|x| {
            [bounds.min.y, bounds.max.y].into_iter().all(|y| {
                [bounds.min.z, bounds.max.z]
                    .into_iter()
                    .all(|z| placement.transform_point3(Vec3::new(x, y, z)).is_finite())
            })
        })
}

impl Default for SceneMesh {
    fn default() -> Self {
        Self::new(Mesh::empty())
    }
}
