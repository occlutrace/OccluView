use super::super::selection_overlay::selection_overlay_for_scene;
use super::super::{
    build_proj_matrix, build_view_matrix, camera_studio_light_dir, egui, AppErrorAction,
    AppErrorDialog, Context, CutTool, GpuCamera, Instant, Offscreen, RenderedFrame, Result, Scene,
    SceneContext, ThumbnailSpec, ViewportSpec,
};
use super::frame::transformed_bbox;
use anyhow::Error;
use occluview_core::Aabb;
pub(in crate::app) use occluview_render::RenderError;
use occluview_render::{
    AdapterPolicy, PreparedSceneClipRequest, PreparedSceneTopology, PreparedViewportClipRequest,
    PreparedViewportRequest, RenderDeadline,
};
use std::time::Duration;

const OFFSCREEN_INITIALIZATION_TIMEOUT: Duration = Duration::from_secs(8);
pub(in crate::app) const OFFSCREEN_RENDER_TIMEOUT: Duration = Duration::from_secs(2);
pub(in crate::app) const OFFSCREEN_RETRY_DELAY: Duration = Duration::from_millis(750);

fn terminal_offscreen_render_error(error: &RenderError) -> bool {
    match error {
        RenderError::Surface(_) | RenderError::NoAdapter => true,
        RenderError::ReadbackTimeout { .. } => false,
    }
}

fn retryable_offscreen_render_error(error: &RenderError) -> bool {
    match error {
        RenderError::ReadbackTimeout { .. } => true,
        RenderError::Surface(_) | RenderError::NoAdapter => false,
    }
}

/// Why the offscreen path declined to start a frame.
///
/// Neither arm submitted work, so neither is a `RenderError`: a request
/// skipped inside the backoff is not a device event, and the latch was set
/// by an earlier failure that already reported its own cause.
#[derive(Debug)]
enum OffscreenGate {
    /// An earlier deadline armed a retry backoff that has not elapsed.
    Deferred,
    /// A terminal graphics fault latched the path off.
    Disabled,
}

impl std::fmt::Display for OffscreenGate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Deferred => {
                formatter.write_str("offscreen rendering is waiting out a retry delay")
            }
            Self::Disabled => formatter.write_str(
                "offscreen rendering is disabled after a previous GPU failure",
            ),
        }
    }
}

impl std::error::Error for OffscreenGate {}

impl SceneContext<'_> {
    /// Whether the selection overlay may draw; hidden while Sculpt is armed or stroking.
    pub(in crate::app) fn selection_overlay_visible(&self) -> bool {
        self.tools.sculpt.armed.is_none() && self.tools.sculpt.stroke.is_none()
    }

    /// Scene bounds for what the renderer shows, using the Sculpt worker shadow for its layer.
    pub(in crate::app) fn effective_scene_bbox(&self, scene: &Scene) -> Aabb {
        let Some(worker) = self.tools.sculpt.worker.as_ref() else {
            return scene.bbox();
        };
        let shadow_handle = worker.shadow();
        let Some(shadow) = shadow_handle.try_read().ok() else {
            return scene.bbox();
        };
        let sculpted_local = Aabb::enclose_points(
            shadow
                .iter()
                .map(|vertex| glam::Vec3::from_array(vertex.position)),
        );
        if sculpted_local.is_empty()
            || !sculpted_local.min.is_finite()
            || !sculpted_local.max.is_finite()
        {
            return scene.bbox();
        }
        scene
            .meshes()
            .iter()
            .filter(|entry| entry.visible)
            .map(|entry| {
                let local = if entry.id() == worker.layer_id {
                    sculpted_local
                } else {
                    entry.mesh.bbox_cached()
                };
                transformed_bbox(local, entry.transform)
            })
            .fold(Aabb::EMPTY, Aabb::enclose_box)
    }

    pub(in crate::app) fn render_now(&mut self, ctx: &egui::Context) {
        let render_started_at = Instant::now();
        let (spec, pixels) = match self.render_scene_pixels() {
            Ok(frame) => frame,
            Err(e) => {
                tracing::error!(error = ?e, "offscreen render failed");
                self.note_render_failure(&e);
                let terminal = self.render.offscreen_failed;
                if terminal {
                    self.ui.app_error = Some(AppErrorDialog {
                        title: self
                            .ui
                            .locale
                            .tr(crate::i18n::message_id!("render-failed-title")),
                        summary: self
                            .ui
                            .locale
                            .tr(crate::i18n::message_id!("render-failed-summary")),
                        details: format!("Render failed\n\n{e:#}"),
                        action: AppErrorAction::RetryGraphics,
                    });
                }
                self.scene_ui.status_message = Some(
                    self.ui
                        .locale
                        .tr(crate::i18n::message_id!("render-failed-status")),
                );
                return;
            }
        };

        let color_image = egui::ColorImage::from_rgba_unmultiplied(
            [usize::from(spec.size_px[0]), usize::from(spec.size_px[1])],
            &pixels,
        );
        // Update one texture id in place; a fresh `load_texture` id is freed before
        // the second viewport pass submits, leaving a destroyed texture.
        if let Some(frame) = self.render.rendered.as_mut() {
            frame.texture.set(color_image, egui::TextureOptions::LINEAR);
            frame.pixels = pixels;
            frame.size_px = spec.size_px;
        } else {
            let texture =
                ctx.load_texture("occluview-mesh", color_image, egui::TextureOptions::LINEAR);
            self.render.rendered = Some(RenderedFrame {
                texture,
                pixels,
                size_px: spec.size_px,
            });
        }
        self.render.invalidation.consume_redraw();
        tracing::info!(
            width_px = spec.size_px[0],
            height_px = spec.size_px[1],
            render_ms = render_started_at.elapsed().as_millis(),
            "viewport frame rendered"
        );
    }

    pub(in crate::app) fn render_cut_now(&mut self, ctx: &egui::Context) {
        let Some(scene) = self.document.scene.clone() else {
            self.tools.cut_view.disable();
            return;
        };
        let bbox = self.effective_scene_bbox(&scene);
        let Some(cut) = self.tools.cut_view.cut_view_spec(bbox) else {
            return;
        };
        let (focus, half_extent) = self.tools.cut_view.cut_view_focus(bbox);
        let basis = self.tools.cut_view.slice_basis();
        let Some((color_image, slice_cam)) =
            self.render_section_pixels(&scene, cut.plane, focus, half_extent, basis)
        else {
            return;
        };
        self.tools.cut_view.store_slice(ctx, color_image, slice_cam);
    }

    pub(in crate::app) fn maybe_render_bridge_split_section(&mut self, ctx: &egui::Context) {
        if !(self.tools.bridge_split_active()
            && self.tools.bridge_split_section.take_needs_render()
            && self.tools.bridge_split_section.wants_offscreen_slice())
        {
            return;
        }
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let Some(frame) = self.tools.bridge_split_section.frame() else {
            return;
        };
        let bbox = self.effective_scene_bbox(&scene);
        let plane = occluview_render::ClipPlane::new(
            frame.normal().to_array(),
            frame.normal().dot(frame.pose().center),
        );
        let (focus, half_extent) = self.tools.bridge_split_section.focus(bbox);
        let basis = self.tools.bridge_split_section.slice_basis();
        let Some((color_image, slice_cam)) =
            self.render_section_pixels(&scene, plane, focus, half_extent, basis)
        else {
            return;
        };
        self.tools
            .bridge_split_section
            .store_slice(ctx, color_image, slice_cam);
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_section_pixels(
        &mut self,
        scene: &Scene,
        plane: occluview_render::ClipPlane,
        focus: glam::Vec3,
        half_extent: f32,
        basis: crate::cut::cut_ruler::SliceBasis,
    ) -> Option<(egui::ColorImage, crate::cut::cut_ruler::SliceCam)> {
        let bbox = self.effective_scene_bbox(scene);
        let restore_deviation = self.align_overlay_is_up();
        if let Err(e) = self.ensure_offscreen() {
            tracing::error!(error = ?e, "section-view offscreen init failed");
            self.note_render_failure(&e);
            return None;
        }
        let offscreen = self.render.offscreen.as_ref()?;
        let mut scene_rebuilt = false;
        if self.render.invalidation.offscreen_scene_stale() {
            let updates = self.prepared_scene_updates(scene);
            let rebuild = self
                .render
                .prepared_scene
                .as_mut()
                .is_none_or(|prepared| !prepared.update(offscreen.renderer(), &updates));
            if rebuild {
                let sources = self.prepared_scene_sources(scene);
                self.render.prepared_scene = Some(offscreen.prepare_scene(&sources));
                scene_rebuilt = true;
            }
            self.render.invalidation.consume_offscreen_scene();
        }
        let sculpt_shadow_pushed = match self.tools.sculpt.worker.as_ref() {
            None => None,
            Some(worker) if !worker.has_uncommitted_geometry() => Some(true),
            Some(worker) => match worker.live_geometry() {
                None => None,
                Some((vertices, indices)) => self.render.prepared_scene.as_mut().map(|prepared| {
                    prepared
                        .write_entry_sculpt_geometry(
                            offscreen.renderer(),
                            &worker.topology,
                            &vertices,
                            &indices,
                        )
                        .is_some()
                }),
            },
        };
        if scene_rebuilt && sculpt_shadow_pushed != Some(true) {
            if let Some(worker) = self.tools.sculpt.worker.as_ref() {
                worker.request_full_sync();
            }
        }
        if (scene_rebuilt && restore_deviation) || self.tools.align.deviation_push_pending {
            self.tools.align.deviation_push_pending = !self.push_deviation_colors_offscreen();
        }
        let pixels = {
            let offscreen = self.render.offscreen.as_ref()?;
            let prepared = self.render.prepared_scene.as_ref()?;
            let camera = occluview_render::cut_view_camera_focused_with_up(
                &plane,
                focus,
                half_extent,
                bbox.half_diagonal(),
                basis.up,
            );
            let spec = ThumbnailSpec {
                size_px: CutTool::preview_size_px(),
                background: self.persistence.settings.viewport_background.linear(),
            };
            match pollster::block_on(offscreen.render_prepared_scene_with_clip_with_deadline(
                PreparedSceneClipRequest {
                    scene: prepared,
                    camera: &camera,
                    clip: &plane,
                    spec,
                    deadline: RenderDeadline::after(OFFSCREEN_RENDER_TIMEOUT),
                },
            )) {
                Ok(p) => p,
                Err(e) => {
                    tracing::error!(error = ?e, "section-view render failed");
                    self.note_offscreen_failure(&e);
                    return None;
                }
            }
        };
        let preview_size = usize::from(CutTool::preview_size_px());
        let color_image =
            egui::ColorImage::from_rgba_unmultiplied([preview_size, preview_size], &pixels);
        let slice_cam = crate::cut::cut_ruler::SliceCam {
            focus,
            normal: glam::Vec3::from_array(plane.normal),
            half_extent,
        };
        Some((color_image, slice_cam))
    }

    pub(in crate::app) fn active_viewport_clip_plane(
        &self,
        bbox: Aabb,
    ) -> occluview_render::ClipPlane {
        if self.tools.bridge_split_active() {
            return self.tools.bridge_split_section.frame().map_or_else(
                occluview_render::ClipPlane::disabled,
                |frame| {
                    occluview_render::ClipPlane::new(
                        frame.normal().to_array(),
                        frame.normal().dot(frame.pose().center),
                    )
                },
            );
        }
        self.tools.cut_view.viewport_clip_plane(bbox)
    }

    pub(in crate::app) fn active_section_panel_rect(
        &self,
        viewport_rect: egui::Rect,
    ) -> Option<egui::Rect> {
        let visible = if self.tools.bridge_split_active() {
            self.tools.bridge_split_section.slice_visible()
        } else {
            self.tools.cut_view.is_active() && self.tools.cut_view.slice_visible()
        };
        visible.then(|| crate::cut::cut_ruler::section_panel_rect(viewport_rect))?
    }

    pub(in crate::app) fn axis_gizmo_is_hidden(&self) -> bool {
        self.tools.cut_view.is_active() && self.tools.cut_view.slice_visible()
    }

    pub(in crate::app) fn ensure_offscreen(&mut self) -> Result<()> {
        if self.render.offscreen_failed {
            // Checked before the availability gate, which the latch also fails:
            // a terminal cause must be reported as terminal.
            return Err(Error::new(OffscreenGate::Disabled));
        }
        if !self.offscreen_available() {
            // A request skipped inside the backoff submitted no frame, so it is
            // not a readback timeout and must not be classified as one.
            return Err(Error::new(OffscreenGate::Deferred));
        }
        if self.render.offscreen.is_none() {
            self.render.offscreen = Some(
                pollster::block_on(Offscreen::new_with_adapter_policy(
                    AdapterPolicy::HardwareThenFallback,
                    RenderDeadline::after(OFFSCREEN_INITIALIZATION_TIMEOUT),
                ))
                .context("initializing offscreen")?,
            );
        }
        Ok(())
    }

    // Preparation, overlay restore and readback share one frame boundary.
    #[expect(clippy::too_many_lines)]
    pub(in crate::app) fn render_scene_pixels(&mut self) -> Result<(ViewportSpec, Vec<u8>)> {
        if self.render.camera.is_none() {
            self.reset_camera_to_home();
        }
        let scene = self.document.scene.clone().context("no scene loaded")?;
        let bbox = self.effective_scene_bbox(&scene);
        let mut cam = self.render.camera.context("camera unavailable")?;
        cam.fit_clip_planes_to_bbox(bbox);
        self.ensure_offscreen()?;

        let view = build_view_matrix(&cam);
        let proj = build_proj_matrix(&cam, self.render.viewport_aspect);
        let gpu_cam = GpuCamera::new(view, proj, camera_studio_light_dir(&cam), cam.eye());
        let spec = ViewportSpec {
            size_px: self.render.render_extent_px,
            background: self.persistence.settings.viewport_background.linear(),
        };

        let offscreen = self
            .render
            .offscreen
            .as_ref()
            .context("offscreen unavailable")?;
        let restore_deviation = self.align_overlay_is_up();
        let mut scene_rebuilt = false;
        if self.render.invalidation.offscreen_scene_stale() {
            let updates = self.prepared_scene_updates(&scene);
            let rebuild = self
                .render
                .prepared_scene
                .as_mut()
                .is_none_or(|prepared| !prepared.update(offscreen.renderer(), &updates));
            if rebuild {
                let prepare_started_at = Instant::now();
                let sources = self.prepared_scene_sources(&scene);
                let vertex_count: usize = sources
                    .iter()
                    .map(|source| source.mesh.vertices().len())
                    .sum();
                self.render.prepared_scene = Some(offscreen.prepare_scene(&sources));
                scene_rebuilt = true;
                tracing::info!(
                    mesh_count = sources.len(),
                    vertex_count,
                    upload_ms = prepare_started_at.elapsed().as_millis(),
                    "offscreen viewport scene prepared"
                );
            }
            self.render.invalidation.consume_offscreen_scene();
        }
        let sculpt_shadow_pushed = match self.tools.sculpt.worker.as_ref() {
            None => None,
            Some(worker) if !worker.has_uncommitted_geometry() => Some(true),
            Some(worker) => match worker.live_geometry() {
                None => None,
                Some((vertices, indices)) => self.render.prepared_scene.as_mut().map(|prepared| {
                    prepared
                        .write_entry_sculpt_geometry(
                            offscreen.renderer(),
                            &worker.topology,
                            &vertices,
                            &indices,
                        )
                        .is_some()
                }),
            },
        };
        if scene_rebuilt && sculpt_shadow_pushed != Some(true) {
            if let Some(worker) = self.tools.sculpt.worker.as_ref() {
                worker.request_full_sync();
            }
        }
        if (scene_rebuilt && restore_deviation) || self.tools.align.deviation_push_pending {
            self.tools.align.deviation_push_pending = !self.push_deviation_colors_offscreen();
        }
        if self.render.invalidation.offscreen_overlay_stale() {
            let overlay = selection_overlay_for_scene(&scene, &self.document.edit_mode);
            let prepared_overlay = overlay.as_ref().and_then(|overlay| {
                let sources = overlay.prepared_sources();
                let offscreen = self.render.offscreen.as_ref()?;
                Some(offscreen.prepare_scene(&sources))
            });
            self.render.prepared_selection_overlay = prepared_overlay;
            self.render.invalidation.consume_offscreen_overlay();
        }
        let prepared = self
            .render
            .prepared_scene
            .as_ref()
            .context("prepared scene unavailable")?;
        let selection_overlay = self
            .render
            .prepared_selection_overlay
            .as_ref()
            .filter(|_| self.selection_overlay_visible());
        let clip_plane = self.active_viewport_clip_plane(bbox);
        let pixels = if clip_plane.enabled != 0 {
            pollster::block_on(
                offscreen.render_prepared_viewport_with_clip_and_overlay_with_deadline(
                    PreparedViewportClipRequest {
                        scene: prepared,
                        overlay: selection_overlay,
                        camera: &gpu_cam,
                        clip: &clip_plane,
                        spec,
                        show_ghost: self.persistence.settings.show_cut_ghost,
                        deadline: RenderDeadline::after(OFFSCREEN_RENDER_TIMEOUT),
                    },
                ),
            )
        } else {
            pollster::block_on(
                offscreen.render_prepared_viewport_with_overlay_with_deadline(
                    PreparedViewportRequest {
                        scene: prepared,
                        overlay: selection_overlay,
                        camera: &gpu_cam,
                        spec,
                        deadline: RenderDeadline::after(OFFSCREEN_RENDER_TIMEOUT),
                    },
                ),
            )
        }
        .context("rendering viewport")?;
        Ok((spec, pixels))
    }

    /// Record a failed render: consume the redraw, then latch off or set a retry deadline.
    pub(in crate::app) fn note_render_failure(&mut self, error: &Error) {
        if let Some(gate) = error
            .chain()
            .find_map(|cause| cause.downcast_ref::<OffscreenGate>())
        {
            self.render.invalidation.consume_redraw();
            if matches!(gate, OffscreenGate::Disabled) {
                self.render.offscreen_failed = true;
                self.render.offscreen_retry_after = None;
            }
            // `Deferred` leaves the existing deadline alone: only a failed
            // attempt arms a new one, so a skipped request cannot starve the
            // path by pushing the wait out on every repaint.
            return;
        }
        if let Some(render_error) = error
            .chain()
            .find_map(|cause| cause.downcast_ref::<RenderError>())
        {
            self.note_offscreen_failure(render_error);
            return;
        }
        // Untyped causes are treated as terminal.
        self.render.invalidation.consume_redraw();
        self.render.offscreen_failed = true;
        self.render.offscreen_retry_after = None;
    }

    pub(in crate::app) fn offscreen_available(&self) -> bool {
        if self.render.offscreen_failed {
            return false;
        }
        match self.render.offscreen_retry_after {
            Some(deadline) => Instant::now() >= deadline,
            None => true,
        }
    }

    pub(in crate::app) fn note_offscreen_failure(&mut self, error: &RenderError) {
        self.render.invalidation.consume_redraw();
        if terminal_offscreen_render_error(error) {
            self.render.offscreen_failed = true;
            self.render.offscreen_retry_after = None;
            return;
        }
        if retryable_offscreen_render_error(error) {
            self.render.offscreen_retry_after = Some(Instant::now() + OFFSCREEN_RETRY_DELAY);
        }
    }

    /// Replay deviation colours into the prepared buffers; clearing writes the original vertices back.
    pub(in crate::app) fn push_deviation_colors_offscreen(&self) -> bool {
        let (Some(scene), Some(offscreen), Some(prepared)) = (
            self.document.scene.clone(),
            self.render.offscreen.as_ref(),
            self.render.prepared_scene.as_ref(),
        ) else {
            return false;
        };
        let pending = self.tools.align.overlay_colors.clone();
        if pending.is_empty() {
            let mut wrote = true;
            for entry in scene.meshes() {
                let topology = PreparedSceneTopology::from_mesh(&entry.mesh);
                wrote &= prepared.write_entry_vertices(
                    offscreen.renderer(),
                    &topology,
                    entry.mesh.vertices(),
                );
            }
            return wrote;
        }

        let mut wrote = true;
        for (layer, colors) in pending {
            let Some(entry) = super::super::align::layer_of(&scene, layer) else {
                wrote = false;
                continue;
            };
            if colors.len() != entry.mesh.vertices().len() {
                wrote = false;
                continue;
            }
            let mut vertices = entry.mesh.vertices().to_vec();
            for (vertex, color) in vertices.iter_mut().zip(colors.iter()) {
                vertex.color = *color;
            }
            let topology = PreparedSceneTopology::from_mesh(&entry.mesh);
            wrote &= prepared.write_entry_vertices(offscreen.renderer(), &topology, &vertices);
        }
        wrote
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offscreen_render_error_is_classified_exactly_once() {
        let variants = [
            RenderError::Surface("x".to_string()),
            RenderError::ReadbackTimeout {
                timeout: Duration::ZERO,
            },
            RenderError::NoAdapter,
        ];
        for error in &variants {
            assert_ne!(
                terminal_offscreen_render_error(error),
                retryable_offscreen_render_error(error),
                "{error:?} must have exactly one classification"
            );
        }
    }
}
