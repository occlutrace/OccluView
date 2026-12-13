//! Attach and upload per-vertex alignment colours without replacing scene
//! geometry. Both layers may carry an overlay.
//!
//! An overlay lives on the live scene entry, never in the mesh's own vertex
//! colours, so an export does not capture it. A scene install drops a measured
//! overlay it carries.

use std::sync::Arc;

use occluview_core::SceneMeshId;
use occluview_render::PreparedSceneTopology;

use super::layer_of;

/// Opacity of the other scan while the deviation map is up.
const GHOST_OPACITY: f32 = 0.16;

use super::super::SceneContext;

/// Meaning of the current per-vertex colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AlignOverlay {
    /// The meshes show their own colours.
    #[default]
    Nothing,
    /// Measured distances to the other mesh.
    Map,
    /// Which surface takes part in the match.
    Marks,
}

impl SceneContext<'_> {
    /// Attach the measured colours to the mapped layer.
    ///
    /// The upload is left to the viewport sync, which runs once per frame and
    /// knows whether the prepared scene it would write into still exists.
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

    /// Put per-vertex colours on one layer and record what they mean.
    ///
    /// Returns whether they were attached.
    pub(in crate::app) fn attach_overlay_colors(
        &mut self,
        layer: SceneMeshId,
        colors: Vec<[u8; 4]>,
        kind: AlignOverlay,
    ) -> bool {
        let shared = Arc::new(colors);
        let overlay_kind = match kind {
            // A measured map is a reading. Brush markings are paint over the scan.
            AlignOverlay::Map => occluview_core::OverlayKind::Measured,
            _ => occluview_core::OverlayKind::Paint,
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
        // A colour array must match the layer's vertex count.
        if entry.mesh.vertices().len() != shared.len() {
            return false;
        }
        entry.set_overlay(overlay_kind, Some(Arc::clone(&shared)));
        self.store_overlay_colors(layer, shared);
        self.tools.align.overlay = kind;
        // Change only the material data; preserve the prepared scene.
        self.mark_scene_materials_changed();
        self.tools.align.deviation_push_pending = true;
        true
    }

    /// Rewrite only the vertices the last dab touched, and upload only those.
    pub(in crate::app) fn patch_overlay_colors(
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
        // The stored colours and scratch buffer must match this mesh.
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

        // One sorted, in-range index per colour, and reject before mutating the
        // scratch buffer so a partial preview cannot pass as a stroke. The
        // renderer coalesces contiguous runs.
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
        let colors = Arc::make_mut(&mut slot.1);
        for (index, colour) in touched.iter().zip(patched) {
            if let Some(entry) = colors.get_mut(*index as usize) {
                *entry = *colour;
            }
        }
        let shared = Arc::clone(&slot.1);

        // Finish reads through the cloned scene before editing the live scene.
        let topology = PreparedSceneTopology::from_mesh(&entry.mesh);
        let painted = self
            .tools
            .align
            .painted
            .patch(&entry.mesh, &shared, touched)
            .map(<[_]>::to_vec);
        drop(scene);

        // Retain the full array so a later GPU rebuild can restore it.
        if let Some(live) = self.document.live_scene_mut() {
            if let Some(entry) = live
                .meshes_mut()
                .iter_mut()
                .find(|entry| entry.id() == layer)
            {
                let kind = entry
                    .overlay_kind()
                    .unwrap_or(occluview_core::OverlayKind::Paint);
                entry.set_overlay(kind, Some(Arc::clone(&shared)));
            }
        }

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

    /// Remember one layer's colours, replacing whatever it had.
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

    /// Take one layer's overlay off and restore its own vertex colours. Used
    /// when the last mark on that side is cleared.
    pub(in crate::app) fn detach_marks_overlay(&mut self, layer: SceneMeshId) {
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

    /// Replace every overlaid layer's uploaded vertex colours. The CPU meshes
    /// are never touched, so a scan keeps its own colours and an export is
    /// unaffected by what happens to be on screen.
    ///
    /// Returns whether every pending layer reached the GPU. They do not when
    /// there is no prepared scene to write into yet; the caller re-pushes after
    /// the viewport has built one.
    pub(in crate::app) fn push_deviation_colors(&mut self) -> bool {
        let (Some(scene), Some(live_viewport)) = (
            self.document.scene.clone(),
            self.render.live_viewport.clone(),
        ) else {
            return false;
        };
        if self.tools.align.overlay_colors.is_empty() {
            // clear_deviation_overlay already restored the live viewport. A
            // queued no-op lets its caller retire the pending flag cleanly.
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
            // Reuse the existing buffer; only vertex colours changed.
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

    /// Drop every overlay and restore the meshes' own colours.
    pub(in crate::app) fn clear_deviation_overlay(&mut self) {
        self.tools.align.overlay = AlignOverlay::Nothing;
        // Restore the other layer even when no colour array remains.
        self.unghost_layers();
        self.tools.align.deviation_stats = None;
        let had_overlay = !self.tools.align.overlay_colors.is_empty();
        self.tools.align.overlay_colors.clear();
        // The live path restores now. The offscreen path needs one queued write
        // because its prepared scene is intentionally retained.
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

    /// Whether anything is currently overlaid.
    pub(in crate::app) fn align_overlay_is_up(&self) -> bool {
        !self.tools.align.overlay_colors.is_empty()
    }

    /// Put the meshes' own vertex colours back on the GPU, for the layers that
    /// were carrying an overlay. No other layer is rewritten.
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

    /// Fade the other scan while the map is up, so the coincident surfaces do
    /// not read as interpenetrating patches. The layer's own opacity is untouched.
    pub(in crate::app) fn ghost_other_layer(&mut self) {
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

    /// Bring the faded scan back.
    pub(in crate::app) fn unghost_layers(&mut self) {
        if self.tools.align.ghosted.is_empty() {
            return;
        }
        self.tools.align.ghosted.clear();
        self.mark_scene_materials_changed();
    }

    /// The opacity a layer is drawn with this frame: `own`, capped at the ghost
    /// opacity while it is faded.
    pub(in crate::app) fn displayed_opacity(&self, layer: SceneMeshId, own: f32) -> f32 {
        if self.tools.align.ghosted.contains(&layer) {
            own.min(GHOST_OPACITY)
        } else {
            own
        }
    }
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod display_tests;

