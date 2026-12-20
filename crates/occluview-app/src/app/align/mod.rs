//! Align Scans: click routing, painting, and worker job submission.

mod brush;

mod display;

mod drag;

mod fit;

mod panel;

mod pose_mutation;

mod results;

mod session;

use eframe::egui;
use glam::{Affine3A, DVec3, Vec3, Vec3A};
use occluview_align::Rigid;
use occluview_core::{Scene, SceneMesh, SceneMeshId};

use std::sync::Arc;

use super::SceneContext;
use crate::align::drag::DragConstraint;
use crate::align::geometry_cache::transform_key;
use crate::align::markings::{AlignSide, MaskIdentity};
use crate::align::overlay::{PairPaint, paint_pairs};
use crate::align::panel::AlignTab;
use crate::align::state::AlignOverlay;
use crate::align::tool::{AlignPoint, ClickOutcome};
use crate::align::worker::{
    AlignJob, AlignJobKind, AlignWorker, MeasureKey, SurfaceKey, WorldPair,
};
use crate::i18n::message_id;
use crate::viewer::pick_scene_hit;

struct AlignJobRoles {
    moving_id: SceneMeshId,
    fixed_id: SceneMeshId,
    authored_pose: Affine3A,
    pose: Rigid,
    kind: AlignJobKind,
}

struct AlignJobSurfaces {
    moving_positions: Arc<Vec<f32>>,
    moving_indices: Arc<Vec<u32>>,
    fixed_world_positions: Arc<Vec<f32>>,
    fixed_indices: Arc<Vec<u32>>,
    measure_key: MeasureKey,
    mask: Option<Arc<Vec<u8>>>,
    fixed_mask: Option<Arc<Vec<u8>>>,
    settings: crate::align::settings::AlignSettings,
    stale: bool,
}

impl SceneContext<'_> {
    /// One frame of the tool; true when it consumed viewport input.
    pub(super) fn show_align_tool_overlay(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        suppress_click: bool,
        ctx: &egui::Context,
    ) -> bool {
        self.drain_align_worker(ctx);
        if !self.tools.align.tool.is_armed() {
            return false;
        }
        self.forget_removed_align_layers();

        if !self.ui.modal_dialog_open()
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.cancel_align_session(ctx);
            return false;
        }

        let hover = ctx.input(|input| input.pointer.hover_pos());
        if let Some((camera, scene)) = self.render.camera.zip(self.document.scene.clone()) {
            paint_pairs(
                ui.painter(),
                &PairPaint {
                    camera: &camera,
                    viewport_rect: response.rect,
                    scene: &scene,
                    tool: &self.tools.align.tool,
                    rejected: &self.tools.align.rejected,
                    hover: hover.filter(|pos| response.rect.contains(*pos)),
                },
            );
        }

        self.paint_align_turn_ball(ui.painter(), response.rect);

        self.show_align_panel(ctx, response.rect);
        self.paint_align_brush_cursor(ui, response.rect, ctx);

        if self.handle_align_brush_wheel(response, ctx) {
            return true;
        }
        if self.handle_align_undo_click(response, ctx) {
            return true;
        }
        if self.handle_align_brush(response, ctx) {
            return true;
        }
        if self.handle_align_drag(response, ctx) {
            return true;
        }
        if suppress_click {
            return true;
        }
        self.handle_align_click(response, ctx)
    }

    fn forget_removed_align_layers(&mut self) {
        let Some(scene) = self.document.scene.as_ref() else {
            self.tools.align.tool.clear();
            return;
        };
        let live: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
        let named: Vec<SceneMeshId> = [
            self.tools.align.tool.moving_layer(),
            self.tools.align.tool.fixed_layer(),
        ]
        .into_iter()
        .flatten()
        .collect();
        for layer in named {
            if !live.contains(&layer) {
                self.tools.align.tool.forget_layer(layer);
                self.tools.align.fitted = None;
                self.tools.align.settings.show_deviation = false;
                self.clear_align_mask();
                self.tools.align.brush.reset_target();
                self.tools.align.rejected.clear();
                self.clear_align_overlay();
                self.abandon_align_jobs();
            }
        }
    }

    /// Arm the tool; every other viewport tool stands down.
    pub(super) fn arm_align_tool(&mut self, ctx: &egui::Context) {
        if !self.prepare_viewport_tool_entry(super::state_tool::ViewportTool::Align, ctx) {
            return;
        }
        self.tools.align.tool.arm();
        self.tools.align.session_poses =
            self.document.scene.as_ref().map_or_else(Vec::new, |scene| {
                scene
                    .meshes()
                    .iter()
                    .map(|entry| (entry.id(), entry.transform))
                    .collect()
            });
        self.align_worker_mut();
        self.apply_implied_pair();
        self.tools.align.status = Some(match self.tools.align.tool.moving_layer() {
            Some(_) => self.ui.locale.tr(message_id!("align-status-two-scans")),
            None => self.ui.locale.tr(message_id!("align-status-click-moving")),
        });
        ctx.request_repaint();
    }

    /// Disarm and drop all tool state; an open drag is committed first.
    fn disarm_align_tool(&mut self, ctx: &egui::Context) {
        self.finish_align_drag();
        self.reset_align_state_for_scene_clear();
        ctx.request_repaint();
    }

    /// Clear align tool state, overlays, masks, jobs, and session poses.
    pub(super) fn reset_align_state_for_scene_clear(&mut self) {
        self.discard_align_drag();
        self.clear_align_overlay();
        self.clear_align_mask();
        self.tools.align.fitted = None;
        self.tools.align.geometry.clear();
        self.tools.align.tool.disarm();
        self.abandon_align_jobs();
        self.tools.align.status = None;
        self.tools.align.rejected.clear();
        self.tools.align.session_poses.clear();
        self.tools.align.brush.set_armed(false);
        self.tools.align.brush.reset_target();
        self.tools.align.tab = AlignTab::default();
        self.tools.align.constraint = DragConstraint::default();
    }

    /// Display name of a live layer, or `None` when absent.
    pub(super) fn layer_display_name(&self, layer: SceneMeshId) -> Option<String> {
        let scene = self.document.scene.as_ref()?;
        let index = scene
            .meshes()
            .iter()
            .position(|entry| entry.id() == layer)?;
        Some(crate::layers_overlay::layer_label(
            &self.document.current_paths,
            &scene.meshes()[index],
            index,
            &self.ui.locale,
        ))
    }

    pub(super) fn align_active(&self) -> bool {
        self.tools.align.tool.is_armed()
    }

    fn apply_implied_pair(&mut self) {
        let Some(scene) = self.document.scene.as_ref() else {
            return;
        };
        let eligible: Vec<SceneMeshId> = scene
            .meshes()
            .iter()
            .filter(|entry| entry.visible && !entry.mesh.is_point_cloud())
            .map(SceneMesh::id)
            .collect();
        self.tools.align.tool.imply_pair(&eligible);
    }

    /// Route one primary click onto a surface; true when consumed.
    fn handle_align_click(&mut self, response: &egui::Response, ctx: &egui::Context) -> bool {
        if !response.clicked_by(egui::PointerButton::Primary) {
            return false;
        }
        if self.tools.align.tab != AlignTab::Automatically {
            return true;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return false;
        };
        if !self.pointer_on_bare_viewport(ctx, response.rect, pointer) {
            return true;
        }
        let Some((camera, scene)) = self.render.camera.zip(self.document.scene.clone()) else {
            return false;
        };
        let Some(hit) = pick_scene_hit(&camera, response.rect, pointer, &scene) else {
            return true;
        };
        let Some(entry) = scene.meshes().get(hit.layer_index) else {
            return true;
        };
        if entry.mesh.is_point_cloud() {
            self.tools.align.status =
                Some(self.ui.locale.tr(message_id!("align-status-no-surface")));
            return true;
        }

        let inverse = entry.transform.inverse();
        let point = AlignPoint {
            layer: hit.layer_id,
            local: inverse.transform_point3(hit.point),
            normal: triangle_normal(entry, hit.triangle_index),
        };

        let outcome = self.tools.align.tool.click(point);
        if matches!(
            outcome,
            ClickOutcome::StartedPair | ClickOutcome::CompletedPair(_) | ClickOutcome::MovedPending
        ) {
            self.abandon_align_jobs();
            self.tools.align.rejected.clear();
        }
        if self.tools.align.tool.take_role_swap() {
            self.adopt_swapped_roles(self.ui.locale.tr(message_id!("align-status-turned")));
        }
        self.tools.align.status = Some(match outcome {
            ClickOutcome::Ignored => return true,
            ClickOutcome::StartedPair => self.ui.locale.tr(message_id!("align-status-now-other")),
            ClickOutcome::CompletedPair(index) => self.ui.locale.tr_with(
                message_id!("align-pair-placed"),
                &[("n", &(index + 1).to_string())],
            ),
            ClickOutcome::MovedPending => self.ui.locale.tr(message_id!("align-status-moved")),
            ClickOutcome::RefusedThirdLayer => {
                self.ui.locale.tr(message_id!("align-status-wrong-scan"))
            }
        });
        ctx.request_repaint();
        true
    }

    /// Stationary right-click removes the last pending point or pair; true when consumed.
    fn handle_align_undo_click(&mut self, response: &egui::Response, ctx: &egui::Context) -> bool {
        let (pressed, down, motion) = ctx.input(|input| {
            (
                input.pointer.button_pressed(egui::PointerButton::Secondary),
                input.pointer.button_down(egui::PointerButton::Secondary),
                input.pointer.motion().unwrap_or(input.pointer.delta()),
            )
        });
        if pressed {
            self.scene_ui.viewport_secondary_gesture_moved_since_press = false;
        }
        if down && motion.length_sq() > f32::EPSILON {
            self.scene_ui.viewport_secondary_gesture_moved_since_press = true;
        }
        if !response.secondary_clicked()
            || self.scene_ui.viewport_secondary_gesture_moved_since_press
        {
            return false;
        }
        if !self.undo_align_arrow() {
            return false;
        }
        ctx.request_repaint();
        true
    }

    /// Drop the half-placed point, else the last whole arrow.
    fn undo_align_arrow(&mut self) -> bool {
        if !self.tools.align.tool.back() {
            return false;
        }
        self.abandon_align_jobs();
        self.tools.align.rejected.clear();
        self.tools.align.status = Some(match self.tools.align.tool.pairs().len() {
            0 if self.tools.align.tool.pending().is_none() => self
                .ui
                .locale
                .tr(message_id!("align-status-click-alternate")),
            remaining => self.ui.locale.tr_plural(
                message_id!("align-arrow-removed"),
                &[],
                &[("n", remaining)],
            ),
        });
        true
    }

    fn run_align_fit(&mut self) {
        if self.tools.align.tool.pairs().len() > occluview_align::MAX_PAIRS {
            self.tools.align.status = Some(self.ui.locale.tr(message_id!("align-reject-toomany")));
            return;
        }
        let pairs: Vec<WorldPair> = self.align_world_pairs();
        if pairs.is_empty() {
            return;
        }
        self.submit_align_job(AlignJobKind::Align, pairs);
    }

    fn run_align_refine(&mut self) {
        self.submit_align_job(AlignJobKind::Refine, Vec::new());
    }

    fn run_align_measure(&mut self) {
        if !self.align_measure_allowed(AlignJobKind::Measure) {
            return;
        }
        self.submit_align_job(AlignJobKind::Measure, Vec::new());
    }

    /// Whether a job of `kind` is authorized; measurement also needs a visible, authorized map.
    fn align_measure_allowed(&self, kind: AlignJobKind) -> bool {
        kind != AlignJobKind::Measure
            || (self.alignment_measurement_ready() && self.tools.align.settings.show_deviation)
    }

    /// The clicked pairs in the frames each stage expects.
    fn align_world_pairs(&self) -> Vec<WorldPair> {
        let Some(scene) = self.document.scene.as_ref() else {
            return Vec::new();
        };
        let Some(fixed_pose) = self
            .tools
            .align
            .tool
            .fixed_layer()
            .and_then(|id| layer_of(scene, id))
            .map(|entry| entry.transform)
        else {
            return Vec::new();
        };
        self.tools
            .align
            .tool
            .pairs()
            .iter()
            .map(|pair| WorldPair {
                moving: to_dvec3(pair.moving.local),
                moving_normal: to_dvec3(pair.moving.normal),
                fixed: to_dvec3(fixed_pose.transform_point3(pair.fixed.local)),
                fixed_normal: to_dvec3(transform_world_normal(fixed_pose, pair.fixed.normal)),
            })
            .collect()
    }

    fn submit_align_job(&mut self, kind: AlignJobKind, pairs: Vec<WorldPair>) {
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        if !self.align_measure_allowed(kind) {
            return;
        }
        let Some(roles) = self.prepare_align_job_roles(&scene, kind) else {
            return;
        };
        let fit_key = self.current_fit_key();
        let Some(surfaces) = self.align_job_surfaces(&scene, &roles) else {
            return;
        };
        let AlignJobSurfaces {
            moving_positions,
            moving_indices,
            fixed_world_positions,
            fixed_indices,
            measure_key,
            mask,
            fixed_mask,
            settings,
            stale,
        } = surfaces;
        let Some(worker) = self.tools.align.worker.as_ref() else {
            return;
        };
        let accepted = worker.submit(AlignJob {
            generation: worker.generation(),
            request_id: 0,
            kind,
            moving_positions,
            moving_indices,
            fixed_world_positions,
            fixed_indices,
            measure_key,
            pose: roles.pose,
            authored_pose: roles.authored_pose,
            pairs,
            mask,
            fixed_mask,
            settings,
        });
        if !accepted {
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-worker-unavailable")),
            );
            return;
        }
        self.ui.repaint_ctx.request_repaint();
        if kind != AlignJobKind::Measure {
            self.tools.align.pending_fit = fit_key;
            self.tools.align.fitted = None;
            self.tools.align.settings.show_deviation = false;
            if self.tools.align.overlay == AlignOverlay::Map {
                self.clear_align_overlay();
            }
        }
        if stale {
            self.tools.align.status =
                Some(self.ui.locale.tr(message_id!("align-markings-dropped")));
            return;
        }
        self.tools.align.status = Some(match kind {
            AlignJobKind::Align => self.ui.locale.tr(message_id!("align-job-align")),
            AlignJobKind::Refine => self.ui.locale.tr(message_id!("align-job-refine")),
            AlignJobKind::Measure => self.ui.locale.tr(message_id!("align-job-measure")),
        });
    }

    fn prepare_align_job_roles(
        &mut self,
        scene: &Scene,
        kind: AlignJobKind,
    ) -> Option<AlignJobRoles> {
        let worker_alive = !self.align_worker_mut().has_failed();
        if !worker_alive {
            return None;
        }
        let (Some(moving_id), Some(fixed_id)) = (
            self.tools.align.tool.moving_layer(),
            self.tools.align.tool.fixed_layer(),
        ) else {
            self.tools.align.status =
                Some(self.ui.locale.tr(message_id!("align-status-place-first")));
            return None;
        };
        let (Some(moving), Some(fixed)) = (layer_of(scene, moving_id), layer_of(scene, fixed_id))
        else {
            return None;
        };
        if !moving.visible || !fixed.visible {
            let hidden = if moving.visible { fixed_id } else { moving_id };
            let name = self
                .layer_display_name(hidden)
                .unwrap_or_else(|| self.ui.locale.tr(message_id!("align-status-one-scan")));
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr_with(message_id!("align-status-hidden"), &[("name", &name)]),
            );
            return None;
        }

        // The unit scale is left out of the rigid pose; measurement scales positions back to mm.
        let unit_free = moving.transform
            * Affine3A::from_scale(Vec3::splat(moving.mesh_units_to_mm().recip()));
        let rigid_pose = Rigid::from_affine(&unit_free);
        if kind == AlignJobKind::Measure && rigid_pose.is_none() {
            self.tools.align.status = Some(self.ui.locale.tr(message_id!("align-status-scaled")));
            return None;
        }
        let pose = rigid_pose.unwrap_or(Rigid::IDENTITY);
        Some(AlignJobRoles {
            moving_id,
            fixed_id,
            authored_pose: moving.transform,
            pose,
            kind,
        })
    }

    fn align_job_surfaces(
        &mut self,
        scene: &Scene,
        roles: &AlignJobRoles,
    ) -> Option<AlignJobSurfaces> {
        let (Some(moving), Some(fixed)) = (
            layer_of(scene, roles.moving_id),
            layer_of(scene, roles.fixed_id),
        ) else {
            return None;
        };
        let markings = &self.tools.align.markings;
        let geometry = &mut self.tools.align.geometry;
        let mask_revision = markings.revision();
        let moving_key = (moving.mesh.geometry_id(), transform_key(moving.transform));
        let fixed_key = SurfaceKey {
            geometry: fixed.mesh.geometry_id(),
            pose: transform_key(fixed.transform),
            markings: mask_revision,
        };
        let moving_positions = if roles.kind == AlignJobKind::Measure {
            let mm_per_unit = moving.mesh_units_to_mm();
            let local = geometry.local_positions(moving);
            Arc::new(
                local
                    .iter()
                    .map(|value| value * mm_per_unit)
                    .collect::<Vec<f32>>(),
            )
        } else {
            geometry.local_positions(moving)
        };
        let moving_indices = geometry.indices(moving);
        let fixed_world_positions = geometry.world_positions(fixed);
        let fixed_indices = geometry.indices(fixed);
        let moving_marked = mask_identity(moving);
        let fixed_marked = mask_identity(fixed);
        let stale = [
            (AlignSide::Moving, moving_marked),
            (AlignSide::Fixed, fixed_marked),
        ]
        .into_iter()
        .any(|(side, mesh)| markings.stale_for(side, mesh));
        let mask = markings.mask_for(AlignSide::Moving, moving_marked);
        let fixed_mask = markings.mask_for(AlignSide::Fixed, fixed_marked);
        let settings = self.tools.align.settings;
        Some(AlignJobSurfaces {
            moving_positions,
            moving_indices,
            fixed_world_positions,
            fixed_indices,
            measure_key: MeasureKey {
                moving: moving_key,
                fixed: fixed_key,
                mask: mask_revision,
                influence_radius_bits: settings.influence_radius_mm.to_bits(),
                orientation: settings.orientation,
            },
            mask,
            fixed_mask,
            settings,
            stale,
        })
    }

    /// The align worker; a failed one is respawned.
    fn align_worker_mut(&mut self) -> &mut AlignWorker {
        if self
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(AlignWorker::has_failed)
        {
            self.tools.align.worker = None;
        }
        let repaint_ctx = self.ui.repaint_ctx.clone();
        self.tools
            .align
            .worker
            .get_or_insert_with(|| AlignWorker::spawn_with_repaint(repaint_ctx))
    }
}

pub(super) fn layer_of(scene: &Scene, id: SceneMeshId) -> Option<&SceneMesh> {
    scene.meshes().iter().find(|entry| entry.id() == id)
}

fn mask_identity(entry: &SceneMesh) -> MaskIdentity {
    MaskIdentity {
        geometry: entry.mesh.geometry_id(),
        vertex_count: entry.mesh.vertices().len(),
    }
}

/// Geometric normal of one triangle in the layer's local frame; +Z when invalid.
fn triangle_normal(entry: &SceneMesh, triangle: usize) -> Vec3 {
    entry
        .mesh
        .triangle_normal_local_with_vertices(entry.mesh.vertices(), triangle)
        .unwrap_or(Vec3::Z)
}

fn to_dvec3(value: Vec3) -> DVec3 {
    DVec3::new(f64::from(value.x), f64::from(value.y), f64::from(value.z))
}

fn transform_world_normal(transform: Affine3A, local: Vec3) -> Vec3 {
    let world = Vec3::from(transform.matrix3.inverse().transpose() * Vec3A::from(local));
    world.normalize_or_zero()
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;
