//! Painting the markings that best-fit matching ignores, on either scan of the
//! pair.
//!
//! The Mesh selection opens on both scans, so a stroke lands on whichever scan
//! is under the pointer; naming one scan stays available for overlaps.
use glam::DVec3;
use occluview_align::{MaskEdit, Rigid};
use occluview_core::{SceneMesh, SceneMeshId};

use super::super::SceneContext;
use super::display::AlignOverlay;
use super::layer_of;
use crate::align::align_markings::{AlignSide, AutomaticKeep, MarkedMesh, MaskIdentity, MaskCommand};
use crate::viewer::pick_layer_hit;

/// The identity a mask painted on this layer has to match later.
fn mark_identity(entry: &SceneMesh) -> MaskIdentity {
    MaskIdentity {
        geometry: entry.mesh.geometry_id(),
        vertex_count: entry.mesh.vertices().len(),
    }
}

fn resize_align_brush_from_wheel(
    brush: &mut crate::align::align_brush::AlignBrush,
    ctx: &egui::Context,
) -> bool {
    // Shifted wheels arrive as horizontal scroll on some platforms.
    let raw = super::super::app_input::raw_wheel_delta(ctx);
    let scroll = if raw.y.abs() >= raw.x.abs() {
        raw.y
    } else {
        raw.x
    };
    let shift = ctx.input(|input| input.modifiers.shift);
    if !shift || scroll.abs() < f32::EPSILON {
        return false;
    }
    brush.nudge_radius(scroll.signum());
    true
}

impl SceneContext<'_> {
    /// Paint or clear under the pointer; returns whether the brush owns the pointer.
    #[expect(
        clippy::too_many_lines,
        reason = "one stroke transaction pairs hit capture with mask invalidation"
    )]
    pub(in crate::app) fn handle_align_brush(
        &mut self,
        response: &egui::Response,
        ctx: &egui::Context,
    ) -> bool {
        if !self.input_allowed || !self.tools.align.brush.is_armed() {
            return false;
        }
        let primary_down =
            ctx.input(|input| input.pointer.button_down(egui::PointerButton::Primary));
        if !primary_down {
            // Markings changed what would be matched, so drop the stale map instead
            // of recomputing it.
            if self.tools.align.markings.close_stroke() {
                self.invalidate_deviation_map(
                    &self
                        .ui
                        .locale
                        .tr(crate::i18n::message_id!("align-status-markings-changed")),
                );
                // An armed brush owns the release click, or a dab would also drop an arrow.
                return true;
            }
            // A complete tap may arrive with the button up; it still belongs to the brush.
            if !response.clicked_by(egui::PointerButton::Primary) {
                return false;
            }
        }
        let Some(pointer) = response
            .interact_pointer_pos()
            .or_else(|| ctx.input(|input| input.pointer.hover_pos()))
        else {
            return false;
        };
        // The brush's own slider floats over the mesh; dragging it must not paint.
        if !self.pointer_on_bare_viewport(ctx, response.rect, pointer) {
            return false;
        }
        // Drop the scene clone before the preview colours attach, so `Arc::make_mut`
        // does not copy the vertices.
        let target = self.tools.align.brush.target();
        let erases = self
            .tools
            .align
            .brush
            .erases(ctx.input(|input| input.modifiers.shift));
        let radius_mm = f64::from(self.tools.align.brush.radius_mm());
        let mut painted_layers = Vec::new();
        {
            let Some((camera, scene)) = self.render.camera.zip(self.document.scene.clone()) else {
                return false;
            };
            // Every covered side takes the dab where the cursor ray meets it.
            let named: Vec<(AlignSide, SceneMeshId)> = target
                .sides()
                .iter()
                .filter_map(|side| self.side_layer(*side).map(|layer| (*side, layer)))
                .collect();
            if named.is_empty() {
                self.tools.align.status =
                    Some(self.ui.locale.tr(crate::i18n::message_id!("brush-no-mesh")));
                return true;
            }
            for (side, layer_id) in named {
                let Some(hit) = pick_layer_hit(&camera, response.rect, pointer, &scene, layer_id)
                else {
                    continue;
                };
                let Some(entry) = layer_of(&scene, layer_id) else {
                    continue;
                };
                let Some(pose) = Rigid::from_affine(&entry.transform) else {
                    continue;
                };
                let center = DVec3::new(
                    f64::from(hit.point.x),
                    f64::from(hit.point.y),
                    f64::from(hit.point.z),
                );
                // Cached: rebuilding positions per dab copies the whole vertex array.
                let positions = self.tools.align.geometry.local_positions(entry);
                let mesh = MarkedMesh {
                    positions: &positions,
                    pose,
                    vertex_count: entry.mesh.vertices().len(),
                    geometry: entry.mesh.geometry_id(),
                };
                let changed = self.tools.align.markings.dab(
                    side,
                    &mesh,
                    &MaskEdit {
                        center,
                        radius_mm,
                        erase: erases,
                    },
                );
                if changed > 0 {
                    painted_layers.push((layer_id, side));
                }
            }
        }
        if !primary_down {
            self.tools.align.markings.close_stroke();
        }
        if painted_layers.is_empty() {
            // A side that exists but is not under the pointer is not an error.
            return true;
        }
        let reason = self
            .ui
            .locale
            .tr(crate::i18n::message_id!("align-status-markings-changed"));
        self.forget_align_fit(&reason);
        self.tools.align.status = Some(reason);
        for (layer_id, side) in painted_layers {
            self.patch_marks_overlay(layer_id, side);
        }
        ctx.request_repaint();
        true
    }

    /// Shift+wheel resizes the brush instead of zooming.
    pub(in crate::app) fn handle_align_brush_wheel(
        &mut self,
        response: &egui::Response,
        ctx: &egui::Context,
    ) -> bool {
        if !self.input_allowed || !self.tools.align.brush.is_armed() {
            return false;
        }
        // Only over the bare viewport; a wheel over the brush's slider must not resize it.
        let over_viewport = ctx
            .pointer_hover_pos()
            .is_some_and(|pointer| self.pointer_on_bare_viewport(ctx, response.rect, pointer));
        if !over_viewport {
            return false;
        }
        if !resize_align_brush_from_wheel(&mut self.tools.align.brush, ctx) {
            return false;
        }
        let radius_mm = f64::from(self.tools.align.brush.radius_mm());
        self.tools.align.status = Some(self.ui.locale.tr_with(
            crate::i18n::message_id!("align-brush-size-status"),
            &[(
                "size",
                &self.ui.locale.number_format().decimal(radius_mm, 1),
            )],
        ));
        ctx.request_repaint();
        true
    }

    /// Draw the brush footprint under the cursor.
    pub(in crate::app) fn paint_align_brush_cursor(
        &self,
        ui: &egui::Ui,
        viewport_rect: egui::Rect,
        ctx: &egui::Context,
    ) {
        if !self.input_allowed || !self.tools.align.brush.is_armed() {
            return;
        }
        let (Some(camera), Some(pointer)) = (self.render.camera.as_ref(), ctx.pointer_hover_pos())
        else {
            return;
        };
        if !self.pointer_on_bare_viewport(ctx, viewport_rect, pointer) {
            return;
        }
        // Orthographic camera: a millimetre maps to a fixed pixel count.
        let mm_per_pixel = crate::align::align_drag::mm_per_pixel(
            camera.orthographic_height,
            viewport_rect.height(),
        );
        let radius_px = self.tools.align.brush.radius_mm() / mm_per_pixel;
        if !radius_px.is_finite() || radius_px < 2.0 {
            return;
        }
        // Green marks out, red erases; the ring reflects Shift.
        let shift = ctx.input(|input| input.modifiers.shift);
        let ink = if self.tools.align.brush.erases(shift) {
            egui::Color32::from_rgb(196, 82, 72)
        } else {
            egui::Color32::from_rgb(72, 158, 108)
        };
        let canvas = ui.painter();
        canvas.circle_filled(pointer, radius_px, ink.gamma_multiply(0.10));
        canvas.circle_stroke(pointer, radius_px, egui::Stroke::new(1.2_f32, ink));
        canvas.circle_filled(pointer, 1.5, ink.gamma_multiply(0.7));
    }

    /// Apply one whole-mesh command to every side the Mesh selection covers.
    pub(in crate::app) fn apply_align_mask_command(&mut self, command: MaskCommand) {
        // Copied out of the brush so the session can be edited in the loop.
        let sides = self.tools.align.brush.target().sides();
        let mut reached_sides = Vec::new();
        for side in sides {
            // One side at a time: a `SceneMesh` clone is a whole vertex array.
            let taken = {
                let Some(scene) = self.document.scene.clone() else {
                    return;
                };
                self.side_layer(*side)
                    .and_then(|layer| layer_of(&scene, layer).map(|entry| (layer, entry.clone())))
            };
            let Some((layer, entry)) = taken else {
                continue;
            };
            if let Some(outcome) = self.apply_mask_command_to_side(command, *side, &entry) {
                self.repaint_marks_overlay(layer, *side);
                reached_sides.push((*side, outcome));
            }
        }
        if reached_sides.is_empty() {
            // Mark automatic is the only command that can decline: no placeable pair yet.
            self.tools.align.status = Some(if command == MaskCommand::MarkAutomatic {
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("align-status-place-arrow-first"))
            } else {
                self.ui.locale.tr(crate::i18n::message_id!("brush-no-mesh"))
            });
            return;
        }
        // Mark automatic can empty a non-empty mask by covering the whole layer.
        let emptied = command == MaskCommand::MarkAutomatic
            && reached_sides
                .iter()
                .any(|(_, outcome)| outcome.marked == 0 && outcome.vertex_count > 0);
        if emptied {
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("align-mask-automatic-empty")),
            );
            self.invalidate_deviation_map(
                &self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("align-mask-automatic-empty")),
            );
            return;
        }
        let sides: Vec<AlignSide> = reached_sides.iter().map(|(side, _)| *side).collect();
        self.tools.align.status = Some(self.mask_command_report(command, &sides));
        self.invalidate_deviation_map(&self.ui.locale.tr(command.report_key()));
    }

    /// What one whole-mesh command did, in the operator's words.
    fn mask_command_report(&self, command: MaskCommand, reached: &[AlignSide]) -> String {
        let report = self.ui.locale.tr(command.report_key());
        if reached.len() == AlignSide::BOTH.len() {
            return report;
        }
        let Some(side) = reached.first() else {
            return report;
        };
        let name = self.align_roles().map_or_else(
            || match side {
                AlignSide::Moving => self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("align-brush-moving")),
                AlignSide::Fixed => self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("align-brush-fixed")),
            },
            |roles| roles.side_name(*side),
        );
        self.ui
            .locale
            .tr_with(command.report_side_key(), &[("name", &name)])
    }

    /// Run one command against one side; `None` when the transform is not rigid.
    fn apply_mask_command_to_side(
        &mut self,
        command: MaskCommand,
        side: AlignSide,
        entry: &SceneMesh,
    ) -> Option<crate::align::align_markings::MaskCommandOutcome> {
        let pose = Rigid::from_affine(&entry.transform)?;
        // Arrows only touch the surface they were clicked on.
        let keep: Vec<DVec3> = if command == MaskCommand::MarkAutomatic {
            self.side_arrow_points(side, entry)
        } else {
            Vec::new()
        };
        let positions = self.tools.align.geometry.local_positions(entry);
        let mesh = MarkedMesh {
            positions: &positions,
            pose,
            vertex_count: entry.mesh.vertices().len(),
            geometry: entry.mesh.geometry_id(),
        };
        let keep = AutomaticKeep {
            centres: &keep,
            radius_mm: f64::from(self.tools.align.brush.auto_radius_mm()),
        };
        self.tools
            .align
            .markings
            .apply_command(side, command, &mesh, &keep)
    }

    /// The world positions of the arrow ends that sit on one side's mesh.
    fn side_arrow_points(&self, side: AlignSide, entry: &SceneMesh) -> Vec<DVec3> {
        self.tools
            .align
            .tool
            .pairs()
            .iter()
            .map(|pair| match side {
                AlignSide::Moving => pair.moving.local,
                AlignSide::Fixed => pair.fixed.local,
            })
            .map(|local| {
                let world = entry.transform.transform_point3(local);
                DVec3::new(f64::from(world.x), f64::from(world.y), f64::from(world.z))
            })
            .collect()
    }

    fn side_layer(&self, side: AlignSide) -> Option<SceneMeshId> {
        match side {
            AlignSide::Moving => self.tools.align.tool.moving_layer(),
            AlignSide::Fixed => self.tools.align.tool.fixed_layer(),
        }
    }

    /// Drop both masks; a mask is indexed by one layer's vertices.
    pub(in crate::app) fn clear_align_mask(&mut self) {
        self.tools.align.markings.clear();
        // The preview belongs to the markings; a cleared pair must not keep blue.
        if self.tools.align.overlay == AlignOverlay::Marks {
            self.clear_deviation_overlay();
        }
    }

    /// Sync the markings preview with the armed state.
    pub(in crate::app) fn refresh_marks_overlay(&mut self) {
        if !self.tools.align.brush.is_armed() {
            if self.tools.align.overlay == AlignOverlay::Marks {
                self.clear_deviation_overlay();
            }
            // Opening an unmarked brush also hides the map; restore it on close.
            self.measure_if_shown();
            return;
        }
        // Map and markings share the same per-vertex colours, so the brush wins.
        if self.tools.align.overlay == AlignOverlay::Map {
            self.clear_deviation_overlay();
        }
        // Retire a running measurement so it cannot land on the markings.
        if let Some(worker) = self.tools.align.worker.as_ref() {
            worker.bump_generation();
        }
        let mut reached = false;
        for side in AlignSide::BOTH {
            if let Some(layer) = self.side_layer(side) {
                reached |= self.repaint_marks_overlay(layer, side);
            }
        }
        if !reached {
            // Silence reads as a broken brush; the real problem is no named mesh.
            self.tools.align.status =
                Some(self.ui.locale.tr(crate::i18n::message_id!("brush-no-mesh")));
        }
    }

    /// Full rebuild, or detach when the last mark is gone.
    fn repaint_marks_overlay(&mut self, layer: SceneMeshId, side: AlignSide) -> bool {
        let marked = self
            .document
            .scene
            .as_ref()
            .and_then(|scene| layer_of(scene, layer))
            .is_some_and(|entry| self.tools.align.markings.has_marks(side, mark_identity(entry)));
        if !marked {
            self.detach_marks_overlay(layer);
            return true;
        }
        let Some(colors) = self.colours_for_layer(layer, side) else {
            return false;
        };
        self.attach_overlay_colors(layer, colors, AlignOverlay::Marks)
    }

    /// Patch only the vertices the last dab touched, with a full repaint as
    /// fallback. An erasing dab that takes the last mark off detaches the overlay.
    fn patch_marks_overlay(&mut self, layer: SceneMeshId, side: AlignSide) {
        let marked = self
            .document
            .scene
            .as_ref()
            .and_then(|scene| layer_of(scene, layer))
            .is_some_and(|entry| self.tools.align.markings.has_marks(side, mark_identity(entry)));
        if !marked {
            self.detach_marks_overlay(layer);
            return;
        }
        // Copy, not `mem::take`: the markings need the list for the rest of the frame.
        let touched = self.tools.align.markings.touched(side).to_vec();
        let Some(patched) = self.colours_for_touched(layer, side, &touched) else {
            self.repaint_marks_overlay(layer, side);
            return;
        };
        if !self.patch_overlay_colors(layer, &touched, &patched) {
            self.repaint_marks_overlay(layer, side);
        }
    }

    /// Compute colours without retaining a scene handle across the in-place edit.
    fn colours_for_touched(
        &mut self,
        layer: SceneMeshId,
        side: AlignSide,
        touched: &[u32],
    ) -> Option<Vec<[u8; 4]>> {
        let scene = self.document.scene.clone()?;
        let entry = layer_of(&scene, layer)?;
        let mask = self.tools.align.markings.mask_for(side, mark_identity(entry))?;
        let vertices = entry.mesh.vertices();
        Some(
            touched
                .iter()
                .map(|vertex| region_color(vertices, Some(&mask), *vertex as usize))
                .collect(),
        )
    }

    /// One colour per vertex: marked blue where excluded, the scan's own colour elsewhere.
    fn colours_for_layer(&self, layer: SceneMeshId, side: AlignSide) -> Option<Vec<[u8; 4]>> {
        let scene = self.document.scene.as_ref()?;
        let entry = layer_of(scene, layer)?;
        let vertices = entry.mesh.vertices();
        let count = vertices.len();
        let mask = self.tools.align.markings.mask_for(side, mark_identity(entry));
        let mask = mask.as_ref().map(|mask| mask.as_slice());
        // Unmarked vertices keep their own colour, texture and lighting.
        Some(
            (0..count)
                .map(|vertex| region_color(vertices, mask, vertex))
                .collect(),
        )
    }
}

/// Opaque `MARKED_OUT_COLOR` when excluded, else the scan's RGB at paint
/// weight 0; untextured scans take their base colour from it.
fn region_color(
    vertices: &[occluview_core::Vertex],
    mask: Option<&[u8]>,
    vertex: usize,
) -> [u8; 4] {
    if mask.and_then(|mask| mask.get(vertex).copied()) == Some(occluview_align::EXCLUDED) {
        return crate::align::align_markings::MARKED_OUT_COLOR;
    }
    let mut color = vertices
        .get(vertex)
        .map_or([255, 255, 255, 255], |vertex| vertex.color);
    color[3] = 0;
    color
}

#[cfg(test)]
#[path = "brush_tests.rs"]
mod brush_tests;

