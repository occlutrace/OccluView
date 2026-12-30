//! Sculpt cursor painting: pose, color, orientation and tool uniform.

use eframe::egui;
use glam::{DVec3, Mat4, Quat, Vec3};
use occluview_core::{Scene, SceneMesh, SceneMeshId, ScenePickHit};
use occluview_render::{PreparedSceneTopology, SculptToolUniform};

use super::super::{SceneContext, live_viewport, overlay};
use super::cursor_style::{sculpt_cursor_height, sculpt_cursor_linear_rgba, sculpt_cursor_look};
use super::geometry::{orient_tool_axis, sculpt_face_normal};
use super::input::modifier_flags;
use crate::app::workspace::id::SceneKey;
use crate::sculpt::kernel::BrushMode;
use crate::sculpt::tool::{SculptTip, SculptToolKind};
use crate::sculpt::worker::SculptSurfaceQueryError;

#[derive(Clone, Copy)]
struct CursorSurface {
    hit: ScenePickHit,
    normal: Vec3,
    topology: u64,
}

#[derive(Clone, Copy)]
struct CursorAxis {
    direction: Vec3,
    layer: SceneMeshId,
    at: f64,
}

impl SceneContext<'_> {
    /// Paint one live-surface pose; a miss clears it.
    pub(in crate::app) fn paint_sculpt_cursor(
        &self,
        ui: &egui::Ui,
        viewport_response: &egui::Response,
    ) {
        let Some(kind) = self.tools.sculpt.armed else {
            self.publish_sculpt_cursor(None);
            return;
        };
        if !self.document.edit_mode.has_active_session() {
            self.publish_sculpt_cursor(None);
            return;
        }
        if !viewport_response.contains_pointer() {
            self.publish_sculpt_cursor(None);
            return;
        }
        let viewport_rect = viewport_response.rect;
        let Some(camera) = self.render.camera.as_ref() else {
            self.publish_sculpt_cursor(None);
            return;
        };
        let Some(pointer) = ui.ctx().pointer_hover_pos() else {
            self.publish_sculpt_cursor(None);
            return;
        };
        if !viewport_rect.contains(pointer) {
            self.publish_sculpt_cursor(None);
            return;
        }
        let Some(scene) = self.document.scene.as_ref() else {
            self.publish_sculpt_cursor(None);
            return;
        };
        let pose_id = egui::Id::new(("sculpt-cursor-surface", self.scene_key));
        let (hit, normal) = match self.sculpt_surface_query(viewport_rect, pointer) {
            Ok(Some((hit, local_normal))) => {
                let Some(normal) = sculpt_face_normal(scene, &hit, camera, local_normal) else {
                    self.publish_sculpt_cursor(None);
                    return;
                };
                let Some(entry) = scene.meshes().get(hit.layer_index) else {
                    self.publish_sculpt_cursor(None);
                    return;
                };
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        pose_id,
                        CursorSurface {
                            hit,
                            normal,
                            topology: entry.mesh.topology_id(),
                        },
                    )
                });
                (hit, normal)
            }
            Err(SculptSurfaceQueryError::Busy) => {
                let Some(pose) = self.cached_cursor_surface(ui, scene, pose_id) else {
                    self.publish_sculpt_cursor(None);
                    ui.ctx().request_repaint();
                    return;
                };
                // Display only: dabs use their own captured rays, so this is not a miss.
                ui.ctx().request_repaint();
                (pose.hit, pose.normal)
            }
            Ok(None) | Err(SculptSurfaceQueryError::Unavailable) => {
                self.publish_sculpt_cursor(None);
                return;
            }
        };
        self.publish_cursor_tool(ui, kind, hit, normal);
    }

    fn cached_cursor_surface(
        &self,
        ui: &egui::Ui,
        scene: &Scene,
        pose_id: egui::Id,
    ) -> Option<CursorSurface> {
        let cached = ui
            .ctx()
            .data(|data| data.get_temp::<CursorSurface>(pose_id));
        cached.filter(|pose| {
            self.sculpt_target_layer_id(scene) == Some(pose.hit.layer_id)
                && scene
                    .meshes()
                    .get(pose.hit.layer_index)
                    .is_some_and(|entry| {
                        entry.visible
                            && entry.id() == pose.hit.layer_id
                            && entry.mesh.topology_id() == pose.topology
                    })
        })
    }

    fn publish_cursor_tool(
        &self,
        ui: &egui::Ui,
        kind: SculptToolKind,
        hit: ScenePickHit,
        normal: Vec3,
    ) {
        let Some(scene) = self.document.scene.as_ref() else {
            self.publish_sculpt_cursor(None);
            return;
        };
        let Some(entry) = scene.meshes().get(hit.layer_index) else {
            self.publish_sculpt_cursor(None);
            return;
        };
        if entry.id() != hit.layer_id {
            self.publish_sculpt_cursor(None);
            return;
        }
        let Some(camera) = self.render.camera.as_ref() else {
            self.publish_sculpt_cursor(None);
            return;
        };
        let (shift, command) = ui.ctx().input(|input| modifier_flags(input.modifiers));
        let tip = overlay::sculpt_tip(ui.ctx(), self.scene_key);
        let radius_world = overlay::sculpt_radius_mm(ui.ctx(), self.scene_key, tip);
        let strength_setting = overlay::sculpt_strength(ui.ctx(), self.scene_key, kind);
        let mode = kind.brush_mode(shift, command);
        let look = sculpt_cursor_look(mode, tip);
        let color = animate_color(ui.ctx(), self.scene_key, look.color);
        let strength = kind.dab_strength(strength_setting, shift);
        self.prime_hover_wall(mode, hit, entry, radius_world);
        let action = animate_action(ui.ctx(), self.scene_key, look.action);
        let smooth = animate_smooth(ui.ctx(), self.scene_key, look.smooth);
        let axis = self
            .tools
            .sculpt
            .stroke
            .as_ref()
            .and_then(|stroke| stroke.last_ray.as_ref())
            .and_then(|step| step.axis);
        let axis_world = axis
            .map(|axis| entry.transform.transform_vector3(Vec3::from_array(axis)))
            .filter(|axis| axis.is_finite() && axis.length_squared() > f32::EPSILON)
            .map(Vec3::normalize);
        let color_rgba = body_rgba(color, strength);
        let direction = animate_axis(ui.ctx(), self.scene_key, hit.layer_id, normal);
        let base_rotation = Quat::from_rotation_arc(Vec3::Z, direction);
        let tool_rotation = if tip == SculptTip::Knife {
            let fallback_axis = camera
                .view_direction()
                .cross(camera.view_up())
                .normalize_or_zero();
            orient_tool_axis(
                base_rotation,
                direction,
                axis_world.unwrap_or(fallback_axis),
            )
        } else {
            base_rotation
        };
        let tool_width = radius_world;
        let target_height = sculpt_cursor_height(mode, strength, radius_world);
        let tool_length = animate_height(ui.ctx(), self.scene_key, target_height);
        let tool_model = Mat4::from_scale_rotation_translation(
            Vec3::new(tool_width, radius_world, tool_length),
            tool_rotation,
            hit.point + direction * SCULPT_TOOL_LIFT_MM,
        );
        self.publish_sculpt_cursor(Some(live_viewport::SculptCursor {
            target_index: hit.layer_index,
            topology: PreparedSceneTopology::from_mesh(&entry.mesh),
            tool: SculptToolUniform {
                model: tool_model.to_cols_array(),
                color: color_rgba,
                opacity: SCULPT_TOOL_OPACITY,
                shape: look.shape as u32,
                action,
                smooth,
                ..SculptToolUniform::hidden()
            },
        }));
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }

    fn prime_hover_wall(
        &self,
        mode: BrushMode,
        hit: ScenePickHit,
        entry: &SceneMesh,
        radius_world: f32,
    ) {
        if mode == BrushMode::Remove
            && self.tools.sculpt.stroke.is_none()
            && let Some(worker) = self.tools.sculpt.worker.as_ref().filter(|worker| {
                worker.layer_id == hit.layer_id && worker.topology_id == entry.mesh.topology_id()
            })
        {
            let local = worker.world_to_local.transform_point3(hit.point);
            let center = DVec3::new(f64::from(local.x), f64::from(local.y), f64::from(local.z));
            let radius_mm = f64::from(radius_world * worker.local_per_world);
            // Hover wall priming is best effort; refusal is harmless.
            let _ = worker.try_prime_wall_region(center, radius_mm, HOVER_WALL_PRIME_BUDGET);
        }
    }

    /// Publish `cursor`; `None` hides the tool and clears the cached pose and axis.
    pub(in crate::app) fn publish_sculpt_cursor(
        &self,
        cursor: Option<live_viewport::SculptCursor>,
    ) {
        if cursor.is_none() {
            self.ui.repaint_ctx.data_mut(|data| {
                data.remove::<CursorSurface>(surface_pose_id(self.scene_key));
                data.remove::<CursorAxis>(axis_pose_id(self.scene_key));
            });
        }
        let Some(viewport) = self.render.live_viewport.as_ref() else {
            return;
        };
        if let Ok(mut viewport) = viewport.lock() {
            viewport.set_sculpt_cursor(cursor);
        }
    }
}

/// Fade duration for the sculpt cursor overlay in seconds.
const SCULPT_CURSOR_TRANSITION_SEC: f32 = 0.07;

/// Opacity of the rendered sculpt cursor overlay.
const SCULPT_TOOL_OPACITY: f32 = 0.8;

const HOVER_WALL_PRIME_BUDGET: usize = 128;

/// Cursor lift above the surface in millimeters to avoid z-fighting.
const SCULPT_TOOL_LIFT_MM: f32 = 0.02;

/// Number of RGBA channels in a cursor color.
const RGBA_CHANNELS: usize = 4;
/// Maximum turn in degrees that still follows the previous cursor axis.
const SCULPT_AXIS_SNAP_DEGREES: f32 = 50.0;
/// Maximum frame interval in seconds used for cursor axis easing.
const SCULPT_AXIS_MAX_FRAME_SEC: f64 = 0.064;
/// Easing time constant of the cursor axis in seconds.
const SCULPT_AXIS_EASE_TAU_SEC: f32 = 0.04;
/// Cosine threshold below which the cursor axis requests another frame.
const SCULPT_AXIS_ALIGNED_COSINE: f32 = 0.99995;
/// Repaint delay while the cursor axis is still easing in milliseconds.
const SCULPT_AXIS_REPAINT_MS: u64 = 16;

fn surface_pose_id(scene_key: SceneKey) -> egui::Id {
    egui::Id::new(("sculpt-cursor-surface", scene_key))
}

fn axis_pose_id(scene_key: SceneKey) -> egui::Id {
    egui::Id::new(("sculpt-cursor-axis", scene_key))
}

fn body_rgba(color: egui::Color32, strength: f32) -> [f32; RGBA_CHANNELS] {
    let low = sculpt_cursor_linear_rgba(color);
    let high = egui::Rgba::from(color).to_array();
    // The Smooth dome starts at low strength, so the colour keeps a floor that
    // stays readable on tan and enamel surfaces.
    let saturation = 0.5 + 0.5 * strength.clamp(0.0, 1.0).sqrt();
    [
        low[0] + (high[0] - low[0]) * saturation,
        low[1] + (high[1] - low[1]) * saturation,
        low[2] + (high[2] - low[2]) * saturation,
        1.0,
    ]
}

/// Ease the display axis; a new layer or a turn over 50 degrees snaps.
fn animate_axis(
    context: &egui::Context,
    scene_key: SceneKey,
    layer: SceneMeshId,
    target: Vec3,
) -> Vec3 {
    let id = axis_pose_id(scene_key);
    let now = context.input(|input| input.time);
    let previous = context.data(|data| data.get_temp::<CursorAxis>(id));
    let direction = previous
        .filter(|pose| {
            pose.layer == layer
                && pose.direction.dot(target) >= SCULPT_AXIS_SNAP_DEGREES.to_radians().cos()
        })
        .map_or(target, |pose| {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "elapsed time is clamped to 0.064 s before conversion to f32"
            )]
            let dt = (now - pose.at).clamp(0.0, SCULPT_AXIS_MAX_FRAME_SEC) as f32;
            pose.direction
                .lerp(target, 1.0 - (-dt / SCULPT_AXIS_EASE_TAU_SEC).exp())
                .normalize_or_zero()
        });
    if direction.dot(target) < SCULPT_AXIS_ALIGNED_COSINE {
        context.request_repaint_after(std::time::Duration::from_millis(SCULPT_AXIS_REPAINT_MS));
    }
    context.data_mut(|data| {
        data.insert_temp(
            id,
            CursorAxis {
                direction,
                layer,
                at: now,
            },
        )
    });
    direction
}

fn animate_height(context: &egui::Context, scene_key: SceneKey, target: f32) -> f32 {
    context.animate_value_with_time(
        egui::Id::new(("sculpt-cursor-height", scene_key)),
        target,
        SCULPT_CURSOR_TRANSITION_SEC,
    )
}

fn animate_color(
    context: &egui::Context,
    scene_key: SceneKey,
    target: egui::Color32,
) -> egui::Color32 {
    let rgba = egui::Rgba::from(target).to_array();
    let red = context.animate_value_with_time(
        egui::Id::new(("sculpt-cursor-red", scene_key)),
        rgba[0],
        SCULPT_CURSOR_TRANSITION_SEC,
    );
    let green = context.animate_value_with_time(
        egui::Id::new(("sculpt-cursor-green", scene_key)),
        rgba[1],
        SCULPT_CURSOR_TRANSITION_SEC,
    );
    let blue = context.animate_value_with_time(
        egui::Id::new(("sculpt-cursor-blue", scene_key)),
        rgba[2],
        SCULPT_CURSOR_TRANSITION_SEC,
    );
    egui::Rgba::from_rgba_unmultiplied(red, green, blue, 1.0).into()
}

fn animate_action(context: &egui::Context, scene_key: SceneKey, target: [f32; 2]) -> [f32; 2] {
    [
        context.animate_value_with_time(
            egui::Id::new(("sculpt-cursor-invert", scene_key)),
            target[0],
            SCULPT_CURSOR_TRANSITION_SEC,
        ),
        context.animate_value_with_time(
            egui::Id::new(("sculpt-cursor-flat", scene_key)),
            target[1],
            SCULPT_CURSOR_TRANSITION_SEC,
        ),
    ]
}

fn animate_smooth(context: &egui::Context, scene_key: SceneKey, target: f32) -> f32 {
    context.animate_value_with_time(
        egui::Id::new(("sculpt-cursor-smooth", scene_key)),
        target,
        SCULPT_CURSOR_TRANSITION_SEC,
    )
}
