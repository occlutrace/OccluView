//! Offscreen rendering: cut view, clip planes, thumbnails, and render deadlines.

use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use eframe::egui;
use glam::Vec3;

use occluview_core::{Aabb, Scene};
use occluview_render::{
    ClipPlane, PreparedScene, PreparedSceneClipRequest, PreparedSceneTopology,
    PreparedViewportClipRequest, PreparedViewportRequest, RenderDeadline, Renderer, ThumbnailSpec,
    ViewportSpec, cut_view_camera_focused_with_up,
};

use crate::app::SceneContext;
use crate::app::align::layer_of;
use crate::app::selection_overlay::selection_overlay_for_scene;
use crate::app::state_render::RenderedFrame;
use crate::app::state_ui::{AppErrorAction, AppErrorDialog};
use crate::cut::cut_ruler::{SliceBasis, SliceCam};
use crate::cut::cut_tool::CutTool;
use crate::sculpt::worker::SculptWorker;
use crate::viewer::gpu_camera;

/// Deadline for one offscreen render and readback.
pub(super) const OFFSCREEN_RENDER_TIMEOUT: Duration = Duration::from_secs(2);

struct SectionPixels<'a> {
    scene: &'a Scene,
    bbox: Aabb,
    plane: ClipPlane,
    focus: Vec3,
    half_extent: f32,
    basis: SliceBasis,
}

/// Upload the sculpt worker's live geometry; after a scene rebuild, ask for a
/// full sync when the upload did not happen.
fn sync_offscreen_sculpt_shadow(
    worker: Option<&SculptWorker>,
    prepared: Option<&mut PreparedScene>,
    renderer: &Renderer,
    scene_rebuilt: bool,
) {
    let pushed = match worker {
        None => None,
        Some(worker) if !worker.has_uncommitted_geometry() => Some(true),
        Some(worker) => match worker.live_geometry() {
            None => None,
            Some((vertices, indices)) => prepared.map(|prepared| {
                prepared
                    .write_entry_sculpt_geometry(renderer, &worker.topology, &vertices, &indices)
                    .is_some()
            }),
        },
    };
    if scene_rebuilt
        && pushed != Some(true)
        && let Some(worker) = worker
    {
        worker.request_full_sync();
    }
}

impl SceneContext<'_> {
    /// Whether the selection overlay may draw; hidden while Sculpt is armed or stroking.
    pub(super) fn selection_overlay_visible(&self) -> bool {
        self.tools.sculpt.armed.is_none() && self.tools.sculpt.stroke.is_none()
    }

    /// Render one offscreen viewport frame into the scene texture and record any failure.
    pub(super) fn render_now(&mut self, ctx: &egui::Context) {
        if self.document.scene.is_none() {
            self.render.invalidation.consume_redraw();
            return;
        }
        let render_started_at = Instant::now();
        let (spec, pixels) = match self.render_scene_pixels() {
            Ok(frame) => frame,
            Err(e) => {
                self.render.invalidation.consume_redraw();
                tracing::error!(error = ?e, "offscreen render failed");
                self.note_render_failure(&e);
                if self.render.offscreen_failed {
                    self.report_render_fault(&e);
                } else {
                    self.scene_ui.status_message = Some(
                        self.ui
                            .locale
                            .tr(crate::i18n::message_id!("render-failed-status")),
                    );
                }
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
        tracing::debug!(
            width_px = spec.size_px[0],
            height_px = spec.size_px[1],
            render_ms = render_started_at.elapsed().as_millis(),
            "viewport frame rendered"
        );
    }

    /// Say that drawing stopped; the recovery dialog waits for any open error dialog.
    fn report_render_fault(&mut self, error: &anyhow::Error) {
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("render-failed-status")),
        );
        self.render.unreported_fault = Some(format!("{error:#}"));
        self.show_unreported_fault();
    }

    /// Raise the recovery dialog for a latched render fault once no dialog is open.
    pub(super) fn show_unreported_fault(&mut self) -> bool {
        if self.ui.app_error.is_some() {
            return false;
        }
        let Some(detail) = self.render.unreported_fault.take() else {
            return false;
        };
        let heading = self
            .ui
            .locale
            .tr(crate::i18n::message_id!("render-failed-details-heading"));
        self.ui.app_error = Some(AppErrorDialog {
            title: self
                .ui
                .locale
                .tr(crate::i18n::message_id!("render-failed-title")),
            summary: self
                .ui
                .locale
                .tr(crate::i18n::message_id!("render-failed-summary")),
            details: format!("{heading}\n\n{detail}"),
            action: AppErrorAction::RetryGraphics,
        });
        true
    }

    /// Render the Cut View slice into the section texture; disable Cut View when no
    /// scene is loaded.
    pub(in crate::app) fn render_cut_now(&mut self, ctx: &egui::Context) -> bool {
        let Some(scene) = self.document.scene.clone() else {
            self.tools.cut_view.disable();
            return true;
        };
        let bbox = self.effective_scene_bbox(&scene);
        let Some(cut) = self.tools.cut_view.cut_view_spec(bbox) else {
            return true;
        };
        let (focus, half_extent) = self.tools.cut_view.cut_view_focus(bbox);
        let basis = self.tools.cut_view.slice_basis();
        let Some((color_image, slice_cam)) = self.render_section_pixels(SectionPixels {
            scene: scene.as_ref(),
            bbox,
            plane: cut.plane,
            focus,
            half_extent,
            basis,
        }) else {
            return false;
        };
        self.tools.cut_view.store_slice(ctx, color_image, slice_cam);
        true
    }

    /// Render the bridge-split section slice when the active panel needs a Mesh-mode frame.
    pub(in crate::app) fn maybe_render_bridge_split_section(&mut self, ctx: &egui::Context) {
        if !self.tools.bridge_split_active() {
            return;
        }
        if !self.tools.bridge_split_section.wants_offscreen_slice() {
            let _ = self.tools.bridge_split_section.take_needs_render();
            return;
        }
        if !self.offscreen_available() {
            self.request_offscreen_retry_wake(ctx);
            return;
        }
        if !self.tools.bridge_split_section.take_needs_render() {
            return;
        }
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let Some(frame) = self.tools.bridge_split_section.frame() else {
            return;
        };
        let bbox = self.effective_scene_bbox(&scene);
        let plane = frame.clip_plane();
        let (focus, half_extent) = self.tools.bridge_split_section.focus(bbox);
        let basis = self.tools.bridge_split_section.slice_basis();
        let Some((color_image, slice_cam)) = self.render_section_pixels(SectionPixels {
            scene: scene.as_ref(),
            bbox,
            plane,
            focus,
            half_extent,
            basis,
        }) else {
            self.tools.bridge_split_section.mark_dirty();
            self.request_offscreen_retry_wake(ctx);
            return;
        };
        self.tools
            .bridge_split_section
            .store_slice(ctx, color_image, slice_cam);
    }

    fn render_section_pixels(
        &mut self,
        pixels: SectionPixels<'_>,
    ) -> Option<(egui::ColorImage, SliceCam)> {
        let SectionPixels {
            scene,
            bbox,
            plane,
            focus,
            half_extent,
            basis,
        } = pixels;
        if let Err(e) = self.ensure_offscreen() {
            tracing::error!(error = ?e, "section-view offscreen init failed");
            self.note_render_failure(&e);
            if self.render.offscreen_failed {
                self.report_render_fault(&e);
            }
            return None;
        }
        self.refresh_offscreen_scene(scene);
        let size_px = CutTool::preview_size_px();
        let rendered = {
            let offscreen = self.render.offscreen.as_ref()?;
            let prepared = self.render.prepared_scene.as_ref()?;
            let camera = cut_view_camera_focused_with_up(
                &plane,
                focus,
                half_extent,
                bbox.half_diagonal(),
                basis.up,
            );
            let spec = ThumbnailSpec {
                size_px,
                background: self.persistence.settings.viewport_background.linear(),
            };
            pollster::block_on(offscreen.render_prepared_scene_with_clip_with_deadline(
                PreparedSceneClipRequest {
                    scene: prepared,
                    camera: &camera,
                    clip: &plane,
                    spec,
                    deadline: RenderDeadline::after(OFFSCREEN_RENDER_TIMEOUT),
                },
            ))
        };
        let pixels = match rendered {
            Ok(pixels) => pixels,
            Err(e) => {
                tracing::error!(error = ?e, "section-view render failed");
                self.note_offscreen_failure(&e);
                if self.render.offscreen_failed {
                    self.report_render_fault(&anyhow::Error::new(e));
                }
                return None;
            }
        };
        let preview_size = usize::from(size_px);
        let color_image =
            egui::ColorImage::from_rgba_unmultiplied([preview_size, preview_size], &pixels);
        let slice_cam = SliceCam {
            focus,
            normal: Vec3::from_array(plane.normal),
            half_extent,
        };
        Some((color_image, slice_cam))
    }

    /// Refresh the prepared scene, its sculpt shadow and any deviation colors.
    fn refresh_offscreen_scene(&mut self, scene: &Scene) {
        let Some(offscreen) = self.render.offscreen.as_ref() else {
            return;
        };
        let restore_deviation = self.align_overlay_is_up();
        let mut scene_rebuilt = false;
        if self.render.invalidation.offscreen_scene_stale() {
            let updates = self.prepared_scene_updates(scene);
            let rebuild = self
                .render
                .prepared_scene
                .as_mut()
                .is_none_or(|prepared| !prepared.update(offscreen.renderer(), &updates));
            if rebuild {
                let prepare_started_at = Instant::now();
                let sources = self.prepared_scene_sources(scene);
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
        sync_offscreen_sculpt_shadow(
            self.tools.sculpt.worker.as_ref(),
            self.render.prepared_scene.as_mut(),
            offscreen.renderer(),
            scene_rebuilt,
        );
        if (scene_rebuilt && restore_deviation) || self.tools.align.overlay_push_pending {
            self.tools.align.overlay_push_pending = !self.push_overlay_colors_offscreen();
        }
    }

    /// Bridge-split clip plane while that tool is active (disabled without a frame), else
    /// Cut View's.
    pub(in crate::app) fn active_viewport_clip_plane(&self, bbox: Aabb) -> ClipPlane {
        if self.tools.bridge_split_active() {
            return self.tools.bridge_split_section.frame().map_or_else(
                ClipPlane::disabled,
                crate::cut::section_view::SectionViewFrame::clip_plane,
            );
        }
        self.tools.cut_view.viewport_clip_plane(bbox)
    }

    // Preparation, overlay restore and readback share one frame boundary.
    fn render_scene_pixels(&mut self) -> Result<(ViewportSpec, Vec<u8>)> {
        if self.render.camera.is_none() {
            self.reset_camera_to_home();
        }
        let scene = self.document.scene.clone().context("no scene loaded")?;
        let bbox = self.effective_scene_bbox(&scene);
        let mut cam = self.render.camera.context("camera unavailable")?;
        cam.fit_clip_planes_to_bbox(bbox);
        self.ensure_offscreen()?;

        let gpu_cam = gpu_camera(&cam, self.render.viewport_aspect);
        let spec = ViewportSpec {
            size_px: self.render.render_extent_px,
            background: self.persistence.settings.viewport_background.linear(),
        };

        self.refresh_offscreen_scene(&scene);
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
        let offscreen = self
            .render
            .offscreen
            .as_ref()
            .context("offscreen unavailable")?;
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

    /// Replay deviation colors into the prepared buffers; every layer without a pending
    /// color array gets its original vertices back.
    fn push_overlay_colors_offscreen(&self) -> bool {
        let (Some(scene), Some(offscreen), Some(prepared)) = (
            self.document.scene.clone(),
            self.render.offscreen.as_ref(),
            self.render.prepared_scene.as_ref(),
        ) else {
            return false;
        };
        let pending = self.tools.align.overlay_colors.clone();
        let mut wrote = true;
        for entry in scene.meshes() {
            let topology = PreparedSceneTopology::from_mesh(&entry.mesh);
            let colors = pending
                .iter()
                .find(|(layer, _)| *layer == entry.id())
                .map(|(_, colors)| colors);
            let matching = colors.filter(|colors| colors.len() == entry.mesh.vertices().len());
            if colors.is_some() && matching.is_none() {
                wrote = false;
            }
            wrote &= match matching {
                Some(colors) => {
                    let mut vertices = entry.mesh.vertices().to_vec();
                    for (vertex, color) in vertices.iter_mut().zip(colors.iter()) {
                        vertex.color = *color;
                    }
                    prepared.write_entry_vertices(offscreen.renderer(), &topology, &vertices)
                }
                None => prepared.write_entry_vertices(
                    offscreen.renderer(),
                    &topology,
                    entry.mesh.vertices(),
                ),
            };
        }
        for (layer, _) in &pending {
            if layer_of(&scene, *layer).is_none() {
                wrote = false;
            }
        }
        wrote
    }
}
