//! Attach, upload, and fade per-vertex alignment overlays without replacing
//! scene geometry. An overlay lives on the live scene entry, never in the mesh's
//! own vertex colors, so an export does not capture it.

use std::sync::Arc;

use occluview_core::{OverlayKind, SceneMeshId};
use occluview_render::PreparedSceneTopology;

use super::super::SceneContext;
use super::super::state_document::DocumentState;
use super::layer_of;

/// Upper bound on the other scan's drawn opacity while the deviation map is up.
const GHOST_OPACITY: f32 = 0.16;

/// The overlay drawn on the live scene: a measured map, brush marks, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AlignOverlay {
    #[default]
    Nothing,
    Map,
    Marks,
}

impl SceneContext<'_> {
    /// Attach the measured colors to the moving layer and fade the fixed one.
    /// The next renderer sync uploads them. Returns false when there is no
    /// moving layer or the attach is refused.
    pub(in crate::app) fn apply_deviation_colors(&mut self, colors: Vec<[u8; 4]>) -> bool {
        let Some(layer) = self.tools.align.tool.moving_layer() else {
            return false;
        };
        if !self.attach_overlay_colors(layer, colors, AlignOverlay::Map) {
            return false;
        }
        self.ghost_other_layer();
        true
    }

    /// Attach one layer's overlay colors as `Map` or `Marks`, refusing `Nothing`.
    /// Returns false when the layer is missing from the live scene or `colors`
    /// does not hold one entry per vertex. A successful attach queues a full
    /// overlay upload for the next renderer sync.
    pub(in crate::app) fn attach_overlay_colors(
        &mut self,
        layer: SceneMeshId,
        colors: Vec<[u8; 4]>,
        kind: AlignOverlay,
    ) -> bool {
        let shared = Arc::new(colors);
        let overlay_kind = match kind {
            AlignOverlay::Map => OverlayKind::Measured,
            AlignOverlay::Marks => OverlayKind::Paint,
            AlignOverlay::Nothing => return false,
        };
        let Some(live) = self.document.live_scene_mut() else {
            return false;
        };
        let Some(entry) = live
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == layer)
        else {
            return false;
        };
        if entry.mesh.vertices().len() != shared.len() {
            return false;
        }
        entry.set_overlay(overlay_kind, Some(Arc::clone(&shared)));
        self.store_overlay_colors(layer, shared);
        self.tools.align.overlay = kind;
        self.mark_scene_materials_changed();
        self.tools.align.deviation_push_pending = true;
        true
    }

    /// Patch the `touched` vertices of one layer's overlay and upload only those.
    /// `touched` must be strictly increasing and in range, with one color per index.
    /// Returns false when the scene, viewport, layer, retained colors, or scratch
    /// slot is missing, when the lists disagree, or when the GPU refuses the write.
    /// The retained array and the live scene take the new colors first, so a caller
    /// that sees false recovers with a full repaint.
    pub(super) fn patch_overlay_colors(
        &mut self,
        layer: SceneMeshId,
        touched: &[u32],
        patched: &[[u8; 4]],
    ) -> bool {
        let (Some(scene), Some(live_viewport)) = (
            self.document.scene.clone(),
            self.render.live_viewport.clone(),
        ) else {
            return false;
        };
        let Some(entry) = layer_of(&scene, layer) else {
            return false;
        };
        let count = entry.mesh.vertices().len();
        let Some(slot) = self
            .tools
            .align
            .overlay_colors
            .iter_mut()
            .find(|(id, colors)| *id == layer && colors.len() == count)
        else {
            return false;
        };
        if !self.tools.align.painted.has_slot_for(&entry.mesh, count) {
            return false;
        }

        // One sorted, in-range index per color; validate before mutating the scratch buffer.
        if touched.len() != patched.len() {
            return false;
        }
        if !touched.windows(2).all(|pair| pair[0] < pair[1])
            || touched
                .iter()
                .any(|index| usize::try_from(*index).map_or(true, |at| at >= count))
        {
            return false;
        }
        let mesh = Arc::clone(&entry.mesh);
        let topology = PreparedSceneTopology::from_mesh(&mesh);
        drop(scene);

        let shared = write_overlay_colors(self.document, layer, &mut slot.1, touched, patched);
        let painted = self
            .tools
            .align
            .painted
            .patch(&mesh, &shared, touched)
            .map(<[_]>::to_vec);

        let Some(painted) = painted else {
            return false;
        };
        let indices: Vec<usize> = touched.iter().map(|index| *index as usize).collect();
        let Ok(viewport) = live_viewport.lock() else {
            return false;
        };
        if !viewport.write_scene_vertices_sparse(&topology, &painted, &indices) {
            return false;
        }
        self.render.invalidation.overlay_tools_changed();
        true
    }

    fn store_overlay_colors(&mut self, layer: SceneMeshId, colors: Arc<Vec<[u8; 4]>>) {
        match self
            .tools
            .align
            .overlay_colors
            .iter_mut()
            .find(|(id, _)| *id == layer)
        {
            Some(slot) => slot.1 = colors,
            None => self.tools.align.overlay_colors.push((layer, colors)),
        }
    }

    /// Take one layer's overlay off and restore its own vertex colors.
    pub(super) fn detach_marks_overlay(&mut self, layer: SceneMeshId) {
        self.tools
            .align
            .overlay_colors
            .retain(|(id, _)| *id != layer);
        let Some(live) = self.document.live_scene_mut() else {
            return;
        };
        let mut cleared = false;
        for entry in live.meshes_mut() {
            if entry.id() == layer && entry.overlay_colors().is_some() {
                entry.clear_overlay();
                cleared = true;
            }
        }
        if !cleared {
            return;
        }
        self.mark_scene_materials_changed();
        self.tools.align.deviation_push_pending = true;
        self.restore_layer_colors(&[layer]);
        self.render.invalidation.overlay_tools_changed();
    }

    /// Upload the retained overlay colors for every overlaid layer without
    /// touching the CPU meshes. Returns true when no overlay is retained, and
    /// false when the scene is gone or a layer or the renderer is not ready for
    /// the write, so the caller keeps the request pending.
    pub(in crate::app) fn push_deviation_colors(&mut self) -> bool {
        let (Some(scene), Some(live_viewport)) = (
            self.document.scene.clone(),
            self.render.live_viewport.clone(),
        ) else {
            return false;
        };
        if self.tools.align.overlay_colors.is_empty() {
            // Already restored; return true so the caller retires the pending flag.
            return true;
        }
        let pending = self.tools.align.overlay_colors.clone();
        let mut wrote = true;
        for (layer, colors) in pending {
            let Some(entry) = layer_of(&scene, layer) else {
                wrote = false;
                continue;
            };
            let topology = PreparedSceneTopology::from_mesh(&entry.mesh);
            // Reuse the existing buffer; only vertex colors changed.
            let Some(painted) = self.tools.align.painted.repaint(&entry.mesh, &colors) else {
                wrote = false;
                continue;
            };
            let Ok(viewport) = live_viewport.lock() else {
                return false;
            };
            wrote &= viewport.write_scene_vertices(&topology, painted);
        }
        self.render.invalidation.overlay_tools_changed();
        wrote
    }

    /// Drop every overlay and its stats, unghost the companion scan, and restore
    /// the meshes' own colors.
    pub(in crate::app) fn clear_deviation_overlay(&mut self) {
        self.tools.align.overlay = AlignOverlay::Nothing;
        self.unghost_layers();
        let had_overlay = !self.tools.align.overlay_colors.is_empty();
        self.tools.align.overlay_colors.clear();
        // The offscreen path needs one queued write; its prepared scene is retained.
        self.tools.align.painted.clear();
        let Some(live) = self.document.live_scene_mut() else {
            self.tools.align.deviation_push_pending = had_overlay;
            return;
        };
        let overlaid: Vec<SceneMeshId> = live
            .meshes_mut()
            .iter_mut()
            .filter(|entry| entry.overlay_colors().is_some())
            .map(|entry| {
                entry.clear_overlay();
                entry.id()
            })
            .collect();
        self.tools.align.deviation_push_pending = had_overlay || !overlaid.is_empty();
        if overlaid.is_empty() {
            return;
        }
        self.mark_scene_materials_changed();
        self.restore_layer_colors(&overlaid);
        self.render.invalidation.overlay_tools_changed();
    }

    /// Whether any layer still carries overlay colors a renderer rebuild must re-upload.
    pub(in crate::app) fn align_overlay_is_up(&self) -> bool {
        !self.tools.align.overlay_colors.is_empty()
    }

    /// Put the meshes' own vertex colors back on the GPU for `layers`; no other layer.
    fn restore_layer_colors(&mut self, layers: &[SceneMeshId]) {
        if layers.is_empty() {
            return;
        }
        let (Some(scene), Some(live_viewport)) = (
            self.document.scene.clone(),
            self.render.live_viewport.clone(),
        ) else {
            return;
        };
        let Ok(viewport) = live_viewport.lock() else {
            return;
        };
        for entry in scene
            .meshes()
            .iter()
            .filter(|entry| layers.contains(&entry.id()))
        {
            let topology = PreparedSceneTopology::from_mesh(&entry.mesh);
            let _ = viewport.write_scene_vertices(&topology, entry.mesh.vertices());
        }
    }

    /// Fade the other scan while the map is up. The layer's own opacity is untouched.
    fn ghost_other_layer(&mut self) {
        if !self.tools.align.ghosted.is_empty() {
            return;
        }
        let Some(other) = self.tools.align.tool.fixed_layer() else {
            return;
        };
        let present = self
            .document
            .scene
            .as_ref()
            .is_some_and(|scene| scene.meshes().iter().any(|entry| entry.id() == other));
        if !present {
            return;
        }
        self.tools.align.ghosted.push(other);
        self.mark_scene_materials_changed();
    }

    /// Stop fading the companion scan and redraw materials.
    fn unghost_layers(&mut self) {
        if self.tools.align.ghosted.is_empty() {
            return;
        }
        self.tools.align.ghosted.clear();
        self.mark_scene_materials_changed();
    }

    /// The opacity a layer is drawn with: `own`, capped at the ghost opacity while faded.
    pub(in crate::app) fn displayed_opacity(&self, layer: SceneMeshId, own: f32) -> f32 {
        if self.tools.align.ghosted.contains(&layer) {
            own.min(GHOST_OPACITY)
        } else {
            own
        }
    }
}

/// Write `patched` over `touched` in `colors` and give the live entry the same
/// array. The live entry's other handle is released for the write, so the edit
/// stays in place instead of copying every vertex's color.
fn write_overlay_colors(
    document: &mut DocumentState,
    layer: SceneMeshId,
    colors: &mut Arc<Vec<[u8; 4]>>,
    touched: &[u32],
    patched: &[[u8; 4]],
) -> Arc<Vec<[u8; 4]>> {
    let mut overlay_kind = None;
    if let Some(live) = document.live_scene_mut() {
        if let Some(entry) = live
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == layer)
        {
            overlay_kind = entry.overlay_kind();
            entry.clear_overlay();
        }
    }
    let written = Arc::make_mut(colors);
    for (index, colour) in touched.iter().zip(patched) {
        if let Some(entry) = written.get_mut(*index as usize) {
            *entry = *colour;
        }
    }
    let shared = Arc::clone(colors);
    // Reattach the full array so a later GPU rebuild can restore it.
    if let Some(live) = document.live_scene_mut() {
        if let Some(entry) = live
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == layer)
        {
            let kind = overlay_kind.unwrap_or(OverlayKind::Paint);
            entry.set_overlay(kind, Some(Arc::clone(&shared)));
        }
    }
    shared
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod display_tests;
