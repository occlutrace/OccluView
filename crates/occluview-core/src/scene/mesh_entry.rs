use std::sync::Arc;

use glam::{Affine3A, Vec3};

use crate::Aabb;
use crate::mesh::Mesh;
use crate::units::{SourceUnit, UnitConfidence, UnitInterpretation};

use super::id::{next_scene_mesh_id, SceneMeshId};
use super::material::default_mesh_tint;

/// What a layer's per-vertex RGBA overlay means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayKind {
    /// A measured color map: vertex colors replace the material and the tint
    /// is skipped; layer opacity still applies.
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

/// A mesh layer with its display state and import provenance.
// Five display toggles, not a state machine; `show_texture` also requires
// `show_vertex_colors`.
#[expect(clippy::struct_excessive_bools)]
#[derive(Clone, Debug)]
pub struct SceneMesh {
    id: SceneMeshId,
    /// Geometry; clones share the same allocation.
    pub mesh: Arc<Mesh>,
    /// Placement applied to the mesh geometry.
    pub transform: Affine3A,
    /// RGBA multiplier applied to the layer's base color; not clamped.
    pub tint: [f32; 4],
    /// Alpha multiplier; [`SceneMesh::with_opacity`] clamps to `0..=1`, direct
    /// writes do not.
    pub opacity: f32,
    /// Whether the layer is drawn.
    pub visible: bool,
    /// Draw triangle edges over the surface.
    pub wireframe: bool,
    /// Color back-facing triangles red as an orientation check.
    pub show_orientation: bool,
    /// Whether vertex colors and textures may replace the neutral material.
    pub show_vertex_colors: bool,
    /// Sample the attached texture when the layer has one and
    /// `show_vertex_colors` is set.
    pub show_texture: bool,
    overlay: Option<MeshOverlay>,
    source_layer_id: Option<SceneMeshId>,
    /// Declared units and the scale applied to reach millimeters.
    import_units: UnitInterpretation,
    import_bbox: Option<Aabb>,
}

impl SceneMesh {
    /// Creates a layer with a new id and default display settings.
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
            visible: true,
            wireframe: false,
            show_orientation: false,
            show_vertex_colors: true,
            show_texture,
            overlay: None,
            source_layer_id: None,
            import_units: UnitInterpretation::assumed_millimeters(),
            import_bbox: None,
        }
    }

    /// Set the unit interpretation and capture the mesh bounds before scaling.
    #[inline]
    #[must_use]
    pub fn with_import_units(mut self, units: UnitInterpretation) -> Self {
        self.import_units = units;
        self.import_bbox = Some(self.mesh.bbox());
        self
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

    /// Copy unit interpretation and import bounds from `source`.
    #[must_use]
    pub fn with_import_provenance(mut self, source: &Self) -> Self {
        self.import_units = source.import_units;
        self.import_bbox = source.import_bbox;
        self
    }

    /// Confirm an explicit source unit and rescale the placement to match.
    ///
    /// On success the transform gains a uniform factor to millimeters,
    /// `import_units` records the new scale and
    /// [`UnitConfidence::ConfirmedByOperator`], and `true` is returned. Returns
    /// `false` and leaves the layer untouched when the layer is `Certain` or
    /// assumed unitless, `interpreted` is `Unitless`, an operator-confirmed layer
    /// is asked for its current scale, the stored scale is not finite and
    /// positive, or the rescaled transform or bounds are not finite. Undo history
    /// must hold the layer before the call.
    #[must_use]
    pub fn confirm_import_units(&mut self, interpreted: SourceUnit) -> bool {
        if !matches!(self.import_units.confidence,
            UnitConfidence::Ambiguous | UnitConfidence::ConfirmedByOperator)
        {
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
        let transform = self.transform
            * Affine3A::from_scale(Vec3::splat(scale_to_mm / previous));
        if !transform.is_finite() {
            return false;
        }
        // A finite transform can still overflow the scaled bounds.
        if !self.mesh.vertices().is_empty() {
            let bounds = self.mesh.bbox();
            for x in [bounds.min.x, bounds.max.x] {
                for y in [bounds.min.y, bounds.max.y] {
                    for z in [bounds.min.z, bounds.max.z] {
                        if !transform.transform_point3(Vec3::new(x, y, z)).is_finite() {
                            return false;
                        }
                    }
                }
            }
        }
        self.transform = transform;
        self.import_units.scale_to_mm = scale_to_mm;
        self.import_units.confidence = UnitConfidence::ConfirmedByOperator;
        true
    }

    /// Replace the overlay colors, or clear them when `colors` is `None`.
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

    /// Set whether the attached texture is sampled; the shader ignores it
    /// while `show_vertex_colors` is off.
    #[inline]
    #[must_use]
    pub fn with_show_texture(mut self, show_texture: bool) -> Self {
        self.show_texture = show_texture;
        self
    }

    /// Return a copy with new geometry, keeping the layer id; the overlay is
    /// dropped.
    #[inline]
    #[must_use]
    pub fn with_mesh(&self, mesh: impl Into<Arc<Mesh>>) -> Self {
        Self {
            id: self.id,
            mesh: mesh.into(),
            transform: self.transform,
            tint: self.tint,
            opacity: self.opacity,
            visible: self.visible,
            wireframe: self.wireframe,
            show_orientation: self.show_orientation,
            show_vertex_colors: self.show_vertex_colors,
            show_texture: self.show_texture,
            // Dropped: the overlay is indexed by the vertices being replaced.
            overlay: None,
            source_layer_id: self.source_layer_id,
            import_units: self.import_units,
            import_bbox: self.import_bbox,
        }
    }
}

impl Default for SceneMesh {
    fn default() -> Self {
        Self::new(Mesh::empty())
    }
}
