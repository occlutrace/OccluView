//! Cut View tool: placement, clipping, and section view.

use eframe::egui;
use glam::Vec3;
use occluview_core::{Aabb, SceneMeshId};
use occluview_mesh_edit::scene::SectionPlane;
use occluview_render::{ClipPlane, CutViewSpec};

use crate::cut::cut_manipulator::{
    CutFrameInput, CutManipulator, CutUpdate, DiscPose, pose_is_valid,
};
use crate::cut::probe_section::SliceProbe;
use crate::cut::section_view::{
    SectionMainView, SectionPanelContent, SectionView, SectionViewFrame, SectionViewUiOutcome,
};

const CUT_PREVIEW_RENDER_SIZE_PX: u16 = 512;

/// Gingiva-warm pink as sRGB fractions, written unencoded to the gamma target.
const CAP_COLOR: [f32; 4] = [0.910, 0.298, 0.294, 1.0];

/// Cut View tool state: disc manipulator, cached clip plane, section view and probe link.
#[derive(Default)]
pub struct CutTool {
    manipulator: CutManipulator,
    cached_clip: Option<(Vec3, f32)>,
    section: SectionView,
    probe_linked: bool,
}

/// UI outcome returned by the cut section panel.
pub type CutToolUiOutcome = SectionViewUiOutcome;

impl CutTool {
    /// Whether the cut tool is armed in follow or planted mode.
    pub fn is_active(&self) -> bool {
        self.manipulator.is_active()
    }

    /// Whether the cut disc is planted at a fixed world pose.
    pub fn is_planted(&self) -> bool {
        self.manipulator.is_planted()
    }

    /// Whether the planted disc came from a wall-thickness probe.
    pub fn is_probe_linked(&self) -> bool {
        self.probe_linked
    }

    /// Current cut disc pose, or `None` when inactive or off the mesh.
    pub fn pose(&self) -> Option<DiscPose> {
        self.manipulator.pose()
    }

    /// Whether the section view has content to show.
    pub fn slice_visible(&self) -> bool {
        self.section.slice_visible()
    }

    /// Whether the section view is in Mesh mode and needs an offscreen render.
    pub fn wants_offscreen_slice(&self) -> bool {
        self.section.wants_offscreen_slice()
    }

    /// Whether `bbox` is non-empty and can be clipped by the cut plane.
    pub fn can_render_bbox(bbox: Aabb) -> bool {
        !bbox.is_empty()
    }

    /// Square edge length in pixels of the offscreen slice preview.
    pub const fn preview_size_px() -> u16 {
        CUT_PREVIEW_RENDER_SIZE_PX
    }

    /// Take and clear the pending offscreen-render request.
    pub fn take_needs_render(&mut self) -> bool {
        self.section.take_needs_render()
    }

    /// Mark the slice stale so the next frame re-renders it.
    pub fn mark_dirty(&mut self) {
        self.section.mark_dirty();
    }

    /// Store a rendered slice image and its camera; ignored until a frame is active.
    pub fn store_slice(
        &mut self,
        ctx: &egui::Context,
        image: egui::ColorImage,
        cam: crate::cut::cut_ruler::SliceCam,
    ) {
        self.section.store_slice(ctx, image, cam);
    }

    /// Turn the cut tool off and clear clip, section view and probe link.
    pub fn disable(&mut self) {
        self.manipulator.disarm();
        self.cached_clip = None;
        self.section.reset();
        self.probe_linked = false;
    }

    /// Cancel an active disc drag, restoring the pose and refreshing the clip plane.
    pub fn cancel_pointer_gesture(&mut self) -> bool {
        if !self.manipulator.cancel_pointer_gesture() {
            return false;
        }
        self.cached_clip = self.manipulator.clip(Vec3::ZERO);
        self.section.sync(self.section_frame());
        self.section.mark_dirty();
        true
    }

    /// Arm the cut tool in follow mode and clear clip, section view and probe link.
    pub fn enable(&mut self) {
        self.manipulator.arm();
        self.cached_clip = None;
        self.section.reset();
        self.probe_linked = false;
    }

    /// Plant `pose` and seed the section ruler from a wall probe; invalid input is ignored.
    pub fn plant_from_probe(&mut self, pose: DiscPose, keep_positive: bool, seed: SliceProbe) {
        if !pose_is_valid(&pose)
            || !seed.entry.is_finite()
            || !seed.exit.is_finite()
            || !seed.thickness_mm.is_finite()
            || seed.thickness_mm < 0.0
        {
            return;
        }
        if !self.manipulator.is_active() {
            self.manipulator.arm();
            self.section.reset();
        }
        self.manipulator.plant_pose(pose, keep_positive);
        self.probe_linked = true;
        self.cached_clip = self.manipulator.clip(Vec3::ZERO);
        self.section.sync(self.section_frame());
        self.section
            .set_measure_mode(crate::cut::cut_ruler::SliceMeasureMode::Thickness);
        self.section
            .set_thickness(seed.entry, seed.exit, seed.thickness_mm);
    }

    /// Advance the cut tool by one frame and return the manipulator result.
    pub fn update(&mut self, frame: &CutFrameInput, eye: Vec3) -> CutUpdate {
        let mut out = self.manipulator.update(frame);
        self.cached_clip = self.manipulator.clip(eye);
        let synced = self.section.sync(self.section_frame());
        out.set_pose_changed(out.pose_changed() || synced);
        if out.exited() {
            self.disable();
        }
        out
    }

    /// Sync the section orientation to the main view; returns whether it changed.
    pub fn sync_main_view(&mut self, main_view: SectionMainView) -> bool {
        self.section.sync_main_view(main_view)
    }

    /// Clipping plane as a section plane for the current frame, if posed.
    pub fn section_plane(&self) -> Option<SectionPlane> {
        self.section.section_plane()
    }

    /// Focus point and half-extent for framing the cut view around `bbox`.
    pub fn cut_view_focus(&self, bbox: Aabb) -> (Vec3, f32) {
        self.section.focus(bbox)
    }

    /// In-plane axes of the current section image.
    pub fn slice_basis(&self) -> crate::cut::cut_ruler::SliceBasis {
        self.section.slice_basis()
    }

    /// Zoom the slice at `pointer` by wheel `notches`, scaling the disc radius; reports change.
    pub fn zoom_slice_at_cursor(
        &mut self,
        viewport_rect: egui::Rect,
        pointer: Option<egui::Pos2>,
        notches: f32,
    ) -> bool {
        let frame = self.section_frame();
        let manipulator = &mut self.manipulator;
        self.section
            .zoom_at_cursor_with_frame(viewport_rect, pointer, notches, |before, after| {
                let pose = manipulator.pose()?;
                let frame = frame?;
                let wanted = crate::cut::cut_manipulator::radius_after_slice_zoom(
                    pose.radius_mm,
                    before,
                    after,
                );
                let next = SectionViewFrame::new(
                    DiscPose {
                        radius_mm: wanted,
                        ..pose
                    },
                    frame.normal(),
                )?;
                manipulator.set_radius_mm(wanted);
                Some(next)
            })
    }

    /// Clip plane for the main viewport; disabled when inactive, probe-linked or without a bbox.
    pub fn viewport_clip_plane(&self, bbox: Aabb) -> ClipPlane {
        if self.probe_linked {
            return ClipPlane::disabled();
        }
        if self.is_active() && Self::can_render_bbox(bbox) {
            self.cached_clip
                .map_or_else(ClipPlane::disabled, |(normal, distance)| {
                    ClipPlane::new(normal.to_array(), distance)
                })
        } else {
            ClipPlane::disabled()
        }
    }

    /// Render spec for the cut view cap, or `None` when inactive, without a bbox or clip.
    pub fn cut_view_spec(&self, bbox: Aabb) -> Option<CutViewSpec> {
        if !(self.is_active() && Self::can_render_bbox(bbox)) {
            return None;
        }
        let (normal, distance) = self.cached_clip?;
        Some(CutViewSpec {
            plane: ClipPlane::new(normal.to_array(), distance),
            cap_color: CAP_COLOR,
            show_hollow: true,
        })
    }

    /// Draw the cut section panel and return its UI outcome.
    pub fn show_section_panel<F>(
        &mut self,
        ui: &mut egui::Ui,
        content: SectionPanelContent<'_, F>,
    ) -> CutToolUiOutcome
    where
        F: Fn(SceneMeshId) -> egui::Color32,
    {
        self.section.show(ui, content)
    }

    fn section_frame(&self) -> Option<SectionViewFrame> {
        self.pose()
            .zip(self.cached_clip)
            .and_then(|(pose, (normal, _))| SectionViewFrame::new(pose, normal))
    }
}

#[cfg(test)]
mod tests;
