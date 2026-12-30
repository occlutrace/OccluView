//! Live `wgpu` viewport bridge for the desktop app.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::{egui, egui_wgpu, wgpu};
use occluview_render::{
    ClipPlane, GpuCamera, GpuTexture, PreparedScene, PreparedSceneDrawRequest, PreparedSceneSource,
    PreparedSceneTopology, PreparedSceneUpdate, RenderError, Renderer, SculptBufferUpdateStats,
    SculptToolUniform, SculptTopologyDelta,
};

pub(super) type SharedLiveViewport = Arc<Mutex<LiveViewport>>;

/// How long a rebuild waits for the old scene's memory before uploading anyway.
const RELEASE_WAIT_LIMIT: Duration = Duration::from_secs(2);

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
    clip_enabled: bool,
    show_ghost: bool,
    prepared_scene: Option<PreparedScene>,
    selection_overlay: Option<PreparedScene>,
    sculpt_cursor: Option<SculptCursor>,
}

impl LiveViewport {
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

    /// `splat_viewport_px` is the painted viewport in physical pixels.
    pub(super) fn update_view(
        &mut self,
        camera: &GpuCamera,
        splat_viewport_px: [u32; 2],
        clip_plane: ClipPlane,
    ) {
        if self.renderer.is_gpu_faulted() {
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

    /// Reconcile the GPU scene with `sources`; returns whether vertex buffers were re-uploaded.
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
            // Two copies of a large scene do not fit on a 4 GB card. A dropped buffer keeps
            // its memory until the device is polled, so release the old scene first.
            if self.prepared_scene.take().is_some()
                && let Err(error) = self.renderer.wait_for_queue_idle_within(RELEASE_WAIT_LIMIT)
            {
                tracing::warn!(%error, "the previous scene was not released before the upload");
            }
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

    /// See [`PreparedScene::adopt_sculpted_mesh`].
    pub(super) fn adopt_sculpted_mesh(
        &mut self,
        topology: &PreparedSceneTopology,
        mesh: &occluview_core::Mesh,
    ) -> bool {
        self.prepared_scene
            .as_mut()
            .is_some_and(|scene| scene.adopt_sculpted_mesh(topology, mesh))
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

    pub(super) fn set_sculpt_cursor(&mut self, cursor: Option<SculptCursor>) {
        if self.renderer.is_gpu_faulted() {
            self.sculpt_cursor = None;
            return;
        }
        let tool = cursor.map_or(SculptToolUniform::hidden(), |cursor| cursor.tool);
        self.renderer.set_sculpt_tool(&tool);
        self.sculpt_cursor = cursor;
    }

    pub(super) fn clear(&mut self) {
        self.prepared_scene = None;
        self.clear_overlays();
    }

    pub(super) fn clear_overlays(&mut self) {
        self.selection_overlay = None;
        self.sculpt_cursor = None;
        if self.renderer.is_gpu_faulted() {
            return;
        }
        self.renderer.set_sculpt_tool(&SculptToolUniform::hidden());
    }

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
        let request = PreparedSceneDrawRequest {
            renderer: &self.renderer,
            camera_bg: &self.camera_bind_group,
            fallback_texture_bg: &self.fallback_texture.bind_group,
            clip_bg: &self.clip_bind_group,
        };
        scene.draw_with_clip(render_pass, request);
        if self.clip_enabled && self.show_ghost {
            scene.draw_ghost_side(render_pass, request);
        }
        if let Some(overlay) = self.selection_overlay.as_ref() {
            overlay.draw_with_clip(render_pass, request);
        }
        if let Some(cursor) = self.sculpt_cursor
            && scene.has_visible_sculpt_target(cursor.target_index, &cursor.topology)
        {
            self.renderer.draw_sculpt_tool(
                render_pass,
                &self.camera_bind_group,
                &self.clip_bind_group,
            );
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
