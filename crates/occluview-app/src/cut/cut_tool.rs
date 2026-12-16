//! Cut View tool: placement, clipping, and section view.

use eframe::egui;
use glam::Vec3;
use occluview_core::{Aabb, SceneMeshId};
use occluview_mesh_edit::scene::{SceneSection, SectionPlane};
use occluview_render::{ClipPlane, CutViewSpec};

use crate::cut::cut_manipulator::{
    pose_is_valid, CutFrameInput, CutManipulator, CutUpdate, DiscPose,
};
use crate::cut::probe_section::SliceProbe;
use crate::cut::section_view::{
    SectionMainView, SectionView, SectionViewFrame, SectionViewUiOutcome,
};

const CUT_PREVIEW_RENDER_SIZE_PX: u16 = 512;

/// Gingiva-warm pink as sRGB fractions, written unencoded to the gamma target.
const CAP_COLOR: [f32; 4] = [0.910, 0.298, 0.294, 1.0];

#[derive(Default)]
pub(crate) struct CutTool {
    manipulator: CutManipulator,
    cached_clip: Option<(Vec3, f32)>,
    section: SectionView,
    probe_linked: bool,
}

pub(crate) type CutToolUiOutcome = SectionViewUiOutcome;

impl CutTool {
    pub(crate) fn is_active(&self) -> bool {
        self.manipulator.is_active()
    }

    pub(crate) fn is_planted(&self) -> bool {
        self.manipulator.is_planted()
    }

    pub(crate) fn is_probe_linked(&self) -> bool {
        self.probe_linked
    }

    pub(crate) fn pose(&self) -> Option<DiscPose> {
        self.manipulator.pose()
    }

    pub(crate) fn slice_visible(&self) -> bool {
        self.section.slice_visible()
    }

    pub(crate) fn wants_offscreen_slice(&self) -> bool {
        self.section.wants_offscreen_slice()
    }

    pub(crate) fn can_render_bbox(bbox: Aabb) -> bool {
        !bbox.is_empty()
    }

    pub(crate) const fn preview_size_px() -> u16 {
        CUT_PREVIEW_RENDER_SIZE_PX
    }

    pub(crate) fn take_needs_render(&mut self) -> bool {
        self.section.take_needs_render()
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.section.mark_dirty();
    }

    pub(crate) fn store_slice(
        &mut self,
        ctx: &egui::Context,
        image: egui::ColorImage,
        cam: crate::cut::cut_ruler::SliceCam,
    ) {
        self.section.store_slice(ctx, image, cam);
    }

    pub(crate) fn disable(&mut self) {
        self.manipulator.disarm();
        self.cached_clip = None;
        self.section.reset();
        self.probe_linked = false;
    }

    pub(crate) fn cancel_pointer_gesture(&mut self) -> bool {
        if !self.manipulator.cancel_pointer_gesture() {
            return false;
        }
        self.cached_clip = self.manipulator.clip(Vec3::ZERO);
        self.section.sync(self.section_frame());
        self.section.mark_dirty();
        true
    }

    pub(crate) fn enable(&mut self) {
        self.manipulator.arm();
        self.cached_clip = None;
        self.section.reset();
        self.probe_linked = false;
    }

    pub(crate) fn plant_from_probe(
        &mut self,
        pose: DiscPose,
        keep_positive: bool,
        seed: SliceProbe,
    ) {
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

    pub(crate) fn update(&mut self, frame: &CutFrameInput, eye: Vec3) -> CutUpdate {
        let mut out = self.manipulator.update(frame);
        self.cached_clip = self.manipulator.clip(eye);
        out.pose_changed |= self.section.sync(self.section_frame());
        if out.exited {
            self.disable();
        }
        out
    }

    pub(crate) fn sync_main_view(&mut self, main_view: SectionMainView) -> bool {
        self.section.sync_main_view(main_view)
    }

    pub(crate) fn section_plane(&self) -> Option<SectionPlane> {
        self.section.section_plane()
    }

    pub(crate) fn cut_view_focus(&self, bbox: Aabb) -> (Vec3, f32) {
        self.section.focus(bbox)
    }

    pub(crate) fn slice_basis(&self) -> crate::cut::cut_ruler::SliceBasis {
        self.section.slice_basis()
    }

    pub(crate) fn zoom_slice_at_cursor(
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

    pub(crate) fn viewport_clip_plane(&self, bbox: Aabb) -> ClipPlane {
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

    pub(crate) fn cut_view_spec(&self, bbox: Aabb) -> Option<CutViewSpec> {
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

    #[expect(
        clippy::too_many_arguments,
        reason = "Panel entry takes UI, viewport, section, color map, locale, and unit display."
    )]
    pub(crate) fn show_section_panel<F>(
        &mut self,
        ui: &mut egui::Ui,
        viewport_rect: egui::Rect,
        section: Option<&SceneSection>,
        color_for: F,
        locale: &crate::i18n::LocaleManager,
        unit: crate::app_settings::UnitDisplay,
    ) -> CutToolUiOutcome
    where
        F: Fn(SceneMeshId) -> egui::Color32,
    {
        self.section
            .show(ui, viewport_rect, section, color_for, locale, unit)
    }

    fn section_frame(&self) -> Option<SectionViewFrame> {
        self.pose()
            .zip(self.cached_clip)
            .and_then(|(pose, (normal, _))| SectionViewFrame::new(pose, normal))
    }
}

#[cfg(test)]
#[path = "cut_tool_tests.rs"]
mod tests;
