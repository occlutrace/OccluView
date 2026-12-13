use super::id::{next_scene_mesh_id, SceneMeshId};
use super::material::default_mesh_tint;
use crate::mesh::Mesh;
use crate::units::{SourceUnit, UnitConfidence, UnitInterpretation};
use glam::Affine3A;
use std::sync::Arc;

/// What a layer's per-vertex RGBA overlay means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayKind {
    /// A measured colour map, drawn opaque without the tint.
    #[default]
    Measured,
    /// Paint over the material: RGB is colour, alpha is weight.
    Paint,
}

#[derive(Clone, Debug)]
struct MeshOverlay {
    kind: OverlayKind,
    colors: Arc<Vec<[u8; 4]>>,
}

/// Per-instance mesh entry in a scene.
// Five orthogonal display toggles, not a state machine.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug)]
pub struct SceneMesh {
    id: SceneMeshId,
    /// Shared across scene copies; cloning copies metadata, not buffers.
    pub mesh: Arc<Mesh>,
    pub transform: Affine3A,
    /// Multiplied into the shaded colour; white when the mesh carries colour or texture.
    pub tint: [f32; 4],
    pub opacity: f32,
    pub visible: bool,
    pub wireframe: bool,
    /// Paint back-facing fragments solid red.
    pub show_orientation: bool,
    /// Shade with vertex colours; display only.
    pub show_vertex_colors: bool,
    /// Sample the attached texture; display only.
    pub show_texture: bool,
    /// One colour per mesh vertex.
    overlay: Option<MeshOverlay>,
    /// `None` when this entry is itself a source layer.
    source_layer_id: Option<SceneMeshId>,
    /// Declared units and the scale applied to reach millimetres.
    import_units: UnitInterpretation,
    /// Bounds before placement or edits.
    import_bbox: Option<crate::Aabb>,
}

impl SceneMesh {
    /// Entry with identity transform, default tint, opaque and visible.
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

    /// Set import units and record the current mesh bounds.
    #[inline]
    #[must_use]
    pub fn with_import_units(mut self, units: UnitInterpretation) -> Self {
        self.import_units = units;
        self.import_bbox = Some(self.mesh.bbox());
        self
    }

    #[inline]
    #[must_use]
    pub fn import_units(&self) -> UnitInterpretation {
        self.import_units
    }

    /// Import bounds in the local frame; current bounds when unrecorded.
    #[must_use]
    pub fn import_bbox(&self) -> crate::Aabb {
        self.import_bbox.unwrap_or_else(|| self.mesh.bbox())
    }

    /// Copy source-unit provenance from `source`.
    #[must_use]
    pub fn with_import_provenance(mut self, source: &Self) -> Self {
        self.import_units = source.import_units;
        self.import_bbox = source.import_bbox;
        self
    }

    /// Confirm an explicit source unit. `false` when the units are already
    /// settled, the unit is unitless, the scale repeats, or the result is not finite.
    /// Undo history must hold the layer before the call.
    #[must_use]
    pub fn confirm_import_units(&mut self, interpreted: SourceUnit) -> bool {
        if !matches!(self.import_units.confidence,
            UnitConfidence::Ambiguous | UnitConfidence::ConfirmedByOperator)
        {
            return false;
        }
        let scale_to_mm: f32 = match interpreted {
            SourceUnit::Meters => 1000.0,
            SourceUnit::Millimeters => 1.0,
            SourceUnit::Unitless => return false,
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
            * Affine3A::from_scale(glam::Vec3::splat(scale_to_mm / previous));
        if !transform.is_finite() {
            return false;
        }
        // A finite transform can still overflow the scaled bounds.
        if !self.mesh.vertices().is_empty() {
            let bounds = self.mesh.bbox();
            for x in [bounds.min.x, bounds.max.x] {
                for y in [bounds.min.y, bounds.max.y] {
                    for z in [bounds.min.z, bounds.max.z] {
                        if !transform.transform_point3(glam::Vec3::new(x, y, z)).is_finite() {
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

    /// Attach or clear an overlay in place.
    #[inline]
    pub fn set_overlay(&mut self, kind: OverlayKind, colors: Option<Arc<Vec<[u8; 4]>>>) {
        self.overlay = colors.map(|colors| MeshOverlay { kind, colors });
    }

    /// Attach or clear an overlay, naming what its colours mean.
    #[inline]
    #[must_use]
    pub fn with_overlay(mut self, kind: OverlayKind, colors: Option<Arc<Vec<[u8; 4]>>>) -> Self {
        self.set_overlay(kind, colors);
        self
    }

    #[inline]
    pub fn clear_overlay(&mut self) {
        self.overlay = None;
    }

    #[inline]
    #[must_use]
    pub fn overlay_colors(&self) -> Option<&Arc<Vec<[u8; 4]>>> {
        self.overlay.as_ref().map(|overlay| &overlay.colors)
    }

    /// Estimate the CPU bytes retained, including display paint.
    #[must_use]
    pub fn estimated_memory_bytes(&self) -> u64 {
        let overlay_bytes = self
            .overlay_colors()
            .map_or(0, |colors| colors.capacity().saturating_mul(4));
        self.mesh
            .estimated_memory_bytes()
            .saturating_add(u64::try_from(overlay_bytes).unwrap_or(u64::MAX))
    }

    #[inline]
    #[must_use]
    pub fn overlay_kind(&self) -> Option<OverlayKind> {
        self.overlay.as_ref().map(|overlay| overlay.kind)
    }

    #[inline]
    #[must_use]
    pub fn id(&self) -> SceneMeshId {
        self.id
    }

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

    #[inline]
    #[must_use]
    pub fn with_source_layer_id(mut self, source_layer_id: SceneMeshId) -> Self {
        self.source_layer_id = Some(source_layer_id);
        self
    }

    #[inline]
    #[must_use]
    pub fn with_transform(mut self, t: Affine3A) -> Self {
        self.transform = t;
        self
    }

    /// Set the tint. Not clamped; see the `tint` field.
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

    #[inline]
    #[must_use]
    pub fn with_wireframe(mut self, wireframe: bool) -> Self {
        self.wireframe = wireframe;
        self
    }

    #[inline]
    #[must_use]
    pub fn with_show_vertex_colors(mut self, show_vertex_colors: bool) -> Self {
        self.show_vertex_colors = show_vertex_colors;
        self
    }

    #[inline]
    #[must_use]
    pub fn with_show_texture(mut self, show_texture: bool) -> Self {
        self.show_texture = show_texture;
        self
    }

    /// Same identity and display settings, new geometry.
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
            // Kept: same layer, same file provenance.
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
