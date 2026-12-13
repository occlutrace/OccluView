//! Live `wgpu` viewport bridge for the desktop app.

use eframe::{egui, egui_wgpu, wgpu};
use occluview_render::{
    ClipPlane, GpuCamera, GpuTexture, PreparedScene, PreparedSceneSource, PreparedSceneTopology,
    PreparedSceneUpdate, RenderError, Renderer, SculptBufferUpdateStats, SculptToolUniform,
    SculptTopologyDelta,
};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub(super) type SharedLiveViewport = Arc<Mutex<LiveViewport>>;

/// One frame's display-only Sculpt cursor, identifying its target by topology.
#[derive(Clone, Copy)]
pub(super) struct SculptCursor {
    pub(super) target_index: usize,
    pub(super) topology: PreparedSceneTopology,
    pub(super) tool: SculptToolUniform,
}

pub(super) struct LiveViewport {
    renderer: Renderer,
    fallback_texture: GpuTexture,
    camera_bind_group: wgpu::BindGroup,
    clip_buffer: wgpu::Buffer,
    clip_bind_group: wgpu::BindGroup,
    /// Whether a cross-section is placed; drives the extra ghost pass.
    clip_enabled: bool,
    /// Whether the cut-away ghost pass may draw at all.
    show_ghost: bool,
    prepared_scene: Option<PreparedScene>,
    selection_overlay: Option<PreparedScene>,
    sculpt_cursor: Option<SculptCursor>,
}

impl LiveViewport {
    /// Forward the device's real texture edge.
    pub(super) fn granted_texture_dimension(&self) -> u32 {
        self.renderer.granted_texture_dimension()
    }

    pub(super) fn from_render_state(
        render_state: &egui_wgpu::RenderState,
        sample_count: u16,
    ) -> Result<SharedLiveViewport, RenderError> {
        let renderer = Renderer::with_shared_device_sample_count(
            Arc::new(render_state.device.clone()),
            Arc::new(render_state.queue.clone()),
            render_state.target_format,
            u32::from(sample_count),
        )?;
        Ok(Self::from_renderer(renderer))
    }

    /// Create a clean peer viewport on the shared device, queue and pipelines.
    pub(super) fn new_peer(&self) -> Result<SharedLiveViewport, RenderError> {
        Ok(Self::from_renderer(self.renderer.new_peer()?))
    }

    fn from_renderer(renderer: Renderer) -> SharedLiveViewport {
        let fallback_texture = GpuTexture::fallback(&renderer, renderer.device(), renderer.queue());
        let camera_bind_group = renderer.camera_bind_group();
        let clip_buffer = renderer.clip_uniform_buffer();
        renderer
            .queue()
            .write_buffer(&clip_buffer, 0, bytemuck::bytes_of(&ClipPlane::disabled()));
        let clip_bind_group = renderer.clip_bind_group(&clip_buffer);
        Arc::new(Mutex::new(Self {
            renderer,
            fallback_texture,
            camera_bind_group,
            clip_buffer,
            clip_bind_group,
            clip_enabled: false,
            show_ghost: true,
            prepared_scene: None,
            selection_overlay: None,
            sculpt_cursor: None,
        }))
    }

    pub(super) fn clear_gpu_fault(&mut self) {
        self.renderer.clear_gpu_fault();
    }

    pub(super) fn set_show_ghost(&mut self, show_ghost: bool) {
        self.show_ghost = show_ghost;
    }

    /// `splat_viewport_px` is the physical pixel size of the painted viewport,
    /// not the clamped extent: the splat radius is a pixel quantity.
    pub(super) fn update_view(
        &mut self,
        camera: &GpuCamera,
        splat_viewport_px: [u32; 2],
        clip_plane: ClipPlane,
    ) {
        if self.renderer.is_gpu_faulted() {
            // Nothing is drawn while faulted; the clip buffer keeps its last contents.
            return;
        }
        self.renderer
            .set_point_splat_viewport(splat_viewport_px[0], splat_viewport_px[1]);
        self.renderer.set_camera(camera);
        self.clip_enabled = clip_plane.enabled != 0;
        self.renderer
            .queue()
            .write_buffer(&self.clip_buffer, 0, bytemuck::bytes_of(&clip_plane));
    }

    /// Reconcile the GPU scene with `sources`. Returns whether vertex buffers
    /// were re-uploaded, which erases caller-streamed vertices.
    pub(super) fn sync_scene(
        &mut self,
        sources: &[PreparedSceneSource<'_>],
        updates: &[PreparedSceneUpdate],
    ) -> bool {
        if self.renderer.is_gpu_faulted() {
            return false;
        }
        let rebuild = self
            .prepared_scene
            .as_mut()
            .is_none_or(|scene| !scene.update(&self.renderer, updates));
        if rebuild {
            let prepare_started_at = Instant::now();
            let vertex_count: usize = sources
                .iter()
                .map(|source| source.mesh.vertices().len())
                .sum();
            self.prepared_scene = Some(PreparedScene::prepare(&self.renderer, sources));
            tracing::info!(
                mesh_count = sources.len(),
                vertex_count,
                upload_ms = prepare_started_at.elapsed().as_millis(),
                "live viewport scene prepared"
            );
        }
        rebuild
    }

    /// Push only the `touched` sculpted vertices into the matching prepared entry.
    pub(super) fn write_scene_vertices_sparse(
        &self,
        topology: &PreparedSceneTopology,
        vertices: &[occluview_core::Vertex],
        touched: &[usize],
    ) -> bool {
        !self.renderer.is_gpu_faulted()
            && self.prepared_scene.as_ref().is_some_and(|scene| {
                scene.write_entry_vertices_sparse(&self.renderer, topology, vertices, touched)
            })
    }

    pub(super) fn write_scene_vertices(
        &self,
        topology: &PreparedSceneTopology,
        vertices: &[occluview_core::Vertex],
    ) -> bool {
        !self.renderer.is_gpu_faulted()
            && self
                .prepared_scene
                .as_ref()
                .is_some_and(|scene| scene.write_entry_vertices(&self.renderer, topology, vertices))
    }

    pub(super) fn write_scene_sculpt_delta(
        &mut self,
        topology: &PreparedSceneTopology,
        delta: &SculptTopologyDelta,
    ) -> Option<SculptBufferUpdateStats> {
        if self.renderer.is_gpu_faulted() {
            return None;
        }
        self.prepared_scene
            .as_mut()?
            .write_entry_sculpt_delta(&self.renderer, topology, delta)
    }

    pub(super) fn write_scene_sculpt_geometry(
        &mut self,
        topology: &PreparedSceneTopology,
        vertices: &[occluview_core::Vertex],
        indices: &[u32],
    ) -> Option<SculptBufferUpdateStats> {
        if self.renderer.is_gpu_faulted() {
            return None;
        }
        self.prepared_scene.as_mut()?.write_entry_sculpt_geometry(
            &self.renderer,
            topology,
            vertices,
            indices,
        )
    }

    pub(super) fn has_prepared_scene(&self) -> bool {
        self.prepared_scene.is_some()
    }

    pub(super) fn sync_selection_overlay(&mut self, sources: &[PreparedSceneSource<'_>]) {
        if self.renderer.is_gpu_faulted() {
            self.selection_overlay = None;
            return;
        }
        self.selection_overlay =
            (!sources.is_empty()).then(|| PreparedScene::prepare(&self.renderer, sources));
    }

    /// Replace the display-only Sculpt cursor and upload its uniforms. Clearing
    /// writes hidden values, so a cursor cannot persist after a miss.
    pub(super) fn set_sculpt_cursor(&mut self, cursor: Option<SculptCursor>) {
        if self.renderer.is_gpu_faulted() {
            self.sculpt_cursor = None;
            return;
        }
        let tool = cursor.map_or(SculptToolUniform::hidden(), |cursor| cursor.tool);
        self.renderer.set_sculpt_tool(&tool);
        self.sculpt_cursor = cursor;
    }

    /// Drop the prepared scene, selection overlay and sculpt cursor.
    pub(super) fn clear(&mut self) {
        self.prepared_scene = None;
        self.selection_overlay = None;
        self.sculpt_cursor = None;
        if self.renderer.is_gpu_faulted() {
            return;
        }
        self.renderer.set_sculpt_tool(&SculptToolUniform::hidden());
    }

    /// Take the most recent uncaptured wgpu error, if any.
    pub(super) fn take_gpu_error(&self) -> Option<String> {
        self.renderer.take_gpu_error()
    }

    fn paint(&self, render_pass: &mut wgpu::RenderPass<'static>) {
        if self.renderer.is_gpu_faulted() {
            return;
        }
        let Some(scene) = self.prepared_scene.as_ref() else {
            return;
        };
        scene.draw_with_clip(
            &self.renderer,
            render_pass,
            &self.camera_bind_group,
            &self.fallback_texture.bind_group,
            &self.clip_bind_group,
        );
        // Cut view: draw the cut-away side as a translucent ghost rather than
        // deleting half the model.
        if self.clip_enabled && self.show_ghost {
            scene.draw_ghost_side(
                &self.renderer,
                render_pass,
                &self.camera_bind_group,
                &self.fallback_texture.bind_group,
                &self.clip_bind_group,
            );
        }
        if let Some(overlay) = self.selection_overlay.as_ref() {
            overlay.draw_with_clip(
                &self.renderer,
                render_pass,
                &self.camera_bind_group,
                &self.fallback_texture.bind_group,
                &self.clip_bind_group,
            );
        }
        if let Some(cursor) = self.sculpt_cursor {
            if scene.has_visible_sculpt_target(cursor.target_index, &cursor.topology) {
                self.renderer.draw_sculpt_tool(
                    render_pass,
                    &self.camera_bind_group,
                    &self.clip_bind_group,
                );
            }
        }
    }
}

pub(super) fn paint_callback(
    rect: egui::Rect,
    viewport: SharedLiveViewport,
) -> egui::PaintCallback {
    egui_wgpu::Callback::new_paint_callback(rect, LiveViewportCallback { viewport })
}

struct LiveViewportCallback {
    viewport: SharedLiveViewport,
}

impl egui_wgpu::CallbackTrait for LiveViewportCallback {
    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        _callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let Ok(viewport) = self.viewport.lock() else {
            return;
        };
        viewport.paint(render_pass);
    }
}
