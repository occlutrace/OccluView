//! Passive Section view: framing, ruler, panel controls, and texture; a tool supplies the
//! pose and normal.

use eframe::egui;
use glam::Vec3;
use occluview_core::{Aabb, Camera, SceneMeshId};
use occluview_mesh_edit::scene::{SceneSection, SectionPlane};
use occluview_render::ClipPlane;

use crate::cut::cut_manipulator::{DiscPose, pose_moved};
use crate::cut::cut_ruler::{
    CutRuler, SectionDisplay, SectionPanelCommand, SectionRender, SliceBasis, SliceCam,
    SliceMeasureMode,
};
use crate::cut::probe_section::SliceProbe;
use crate::settings::UnitDisplay;

/// Zoom multiplier per section-view wheel notch.
const SLICE_ZOOM_STEP: f32 = 1.15;

/// Minimum section-view zoom multiplier.
const SLICE_ZOOM_MIN: f32 = 0.4;

/// Maximum section-view zoom multiplier; a domain value, not a layout step.
const SLICE_ZOOM_MAX: f32 = 12.0_f32;

/// Smallest framed half-extent of the slice view, in millimeters.
const MIN_SLICE_HALF_EXTENT_MM: f32 = 0.05;

/// Multiple of the disc radius used to frame the slice around the disc.
const SLICE_FRAME_RADIUS_MULTIPLE: f32 = 1.6;

/// Normal-dot tolerance for treating two section frames as the same orientation.
const FRAME_NORMAL_EPS: f32 = 1.0e-5;

#[derive(Clone, Copy, Debug, PartialEq)]
struct SliceView {
    zoom: f32,
    pan: Vec3,
}

impl Default for SliceView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec3::ZERO,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct SectionPrefs {
    mode: SectionDisplay,
    measure_mode: SliceMeasureMode,
    magnet: bool,
}

impl Default for SectionPrefs {
    fn default() -> Self {
        Self {
            mode: SectionDisplay::Lines,
            measure_mode: SliceMeasureMode::Distance,
            magnet: true,
        }
    }
}

/// A world-space section driven by an external tool; `normal` orients the clipping plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionViewFrame {
    pose: DiscPose,
    normal: Vec3,
}

/// Primary viewport orientation reduced to its two screen axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionMainView {
    right: Vec3,
    up: Vec3,
}

impl SectionMainView {
    /// Derive the view's screen right and up axes from `camera`.
    pub fn from_camera(camera: Camera) -> Self {
        let forward = camera.view_direction().normalize_or_zero();
        let up = camera.view_up().normalize_or_zero();
        let right = forward.cross(up).normalize_or_zero();
        Self { right, up }
    }

    fn slice_basis(self, normal: Vec3) -> SliceBasis {
        SliceBasis::from_view_axes(normal, self.right, self.up)
    }
}

impl SectionViewFrame {
    /// Build a frame from `pose` and clipping `normal`; `None` for degenerate or non-finite input.
    pub fn new(pose: DiscPose, normal: Vec3) -> Option<Self> {
        let normal = normal.normalize_or_zero();
        let pose_finite = pose.center.is_finite()
            && pose.plane_normal.is_finite()
            && pose.plane_normal.length_squared() > f32::EPSILON
            && pose.radius_mm.is_finite();
        (normal.is_finite() && normal.length_squared() > f32::EPSILON && pose_finite)
            .then_some(Self { pose, normal })
    }

    fn pose(self) -> DiscPose {
        self.pose
    }

    pub(super) fn normal(self) -> Vec3 {
        self.normal
    }

    /// Clip plane matching this frame's normal and disc center.
    pub fn clip_plane(self) -> ClipPlane {
        ClipPlane::new(self.normal.to_array(), self.normal.dot(self.pose.center))
    }

    fn section_plane(self) -> Option<SectionPlane> {
        SectionPlane::new(self.normal, self.normal.dot(self.pose.center)).ok()
    }

    fn plane_cam(self) -> SliceCam {
        SliceCam {
            focus: self.normal * self.normal.dot(self.pose.center),
            normal: self.normal,
            half_extent: 1.0,
        }
    }
}

/// Passive section-panel session shared by tools that own their own placement.
#[derive(Default)]
pub struct SectionView {
    texture: Option<egui::TextureHandle>,
    slice_cam: Option<SliceCam>,
    ruler: CutRuler,
    slice_ready: bool,
    current_frame: Option<SectionViewFrame>,
    rendered_frame: Option<SectionViewFrame>,
    needs_render: bool,
    slice_view: SliceView,
    prefs: SectionPrefs,
    slice_basis: SliceBasis,
}

/// Section content and labels passed to the panel each frame.
pub struct SectionPanelContent<'a, F> {
    /// Viewport rect the panel docks inside.
    pub viewport_rect: egui::Rect,
    /// Section contours for Lines mode.
    pub section: Option<&'a SceneSection>,
    /// Per-layer contour color lookup.
    pub color_for: F,
    /// Locale used for panel labels and hints.
    pub locale: &'a crate::i18n::LocaleManager,
    /// Length unit for ruler readings.
    pub unit: UnitDisplay,
}

/// What the section panel did this frame for the owning tool.
#[derive(Default)]
pub struct SectionViewUiOutcome {
    /// Whether the viewport should re-render its slice this frame.
    pub viewport_needs_render: bool,
    /// Whether the panel consumed pointer input this frame.
    pub consumed_pointer: bool,
    /// Whether the thickness probe changed this frame.
    pub thickness_changed: bool,
    /// Current thickness probe reading, if a probe is placed.
    pub thickness_probe: Option<SliceProbe>,
    /// Header action requested by the user this frame.
    pub command: SectionPanelCommand,
}

impl SectionView {
    /// Sync to `frame`; reports movement and resets pan/zoom when the plane moved.
    pub fn sync(&mut self, frame: Option<SectionViewFrame>) -> bool {
        let changed = frames_moved(self.current_frame, frame)
            || (self.slice_ready && frames_moved(self.rendered_frame, frame));
        // Reset pan and zoom only when the plane moves; disc resizing keeps the framing.
        let replanted = plane_moved(self.current_frame, frame);
        self.current_frame = frame;
        if let Some(frame) = frame {
            self.ruler.sync_plane(frame.plane_cam());
        }
        if changed {
            self.slice_ready = false;
            self.needs_render = self.wants_offscreen_slice() && self.current_frame.is_some();
        }
        if replanted {
            self.slice_view = SliceView::default();
        }
        changed
    }

    /// Reorient the section image to the primary camera; Mesh mode re-renders offscreen.
    pub fn sync_main_view(&mut self, main_view: SectionMainView) -> bool {
        let Some(frame) = self.current_frame else {
            return false;
        };
        let next = main_view.slice_basis(frame.normal());
        if next == self.slice_basis {
            return false;
        }
        self.slice_basis = next;
        if self.slice_ready {
            self.slice_ready = false;
        }
        self.needs_render = self.wants_offscreen_slice();
        true
    }

    /// Clear texture, ruler, frame and preferences to defaults.
    pub fn reset(&mut self) {
        self.texture = None;
        self.slice_cam = None;
        self.ruler.clear();
        self.slice_ready = false;
        self.current_frame = None;
        self.rendered_frame = None;
        self.needs_render = false;
        self.slice_view = SliceView::default();
        self.prefs = SectionPrefs::default();
        self.slice_basis = SliceBasis::default();
    }

    /// The active section frame, if any.
    pub fn frame(&self) -> Option<SectionViewFrame> {
        self.current_frame
    }

    /// Active frame as a section plane, if posed.
    pub fn section_plane(&self) -> Option<SectionPlane> {
        self.current_frame.and_then(SectionViewFrame::section_plane)
    }

    /// Whether the chosen display mode has drawable content right now.
    pub fn slice_visible(&self) -> bool {
        match self.prefs.mode {
            SectionDisplay::Lines => self.current_frame.is_some(),
            SectionDisplay::Mesh => self.slice_ready && self.slice_cam.is_some(),
        }
    }

    /// Whether the display mode needs an offscreen slice render.
    pub fn wants_offscreen_slice(&self) -> bool {
        matches!(self.prefs.mode, SectionDisplay::Mesh)
    }

    /// Take and clear the pending offscreen-render request.
    pub fn take_needs_render(&mut self) -> bool {
        let needs_render = self.needs_render;
        self.needs_render = false;
        needs_render
    }

    /// Mark the slice stale so the next frame re-renders it.
    pub fn mark_dirty(&mut self) {
        if self.current_frame.is_some() {
            self.slice_ready = false;
            self.needs_render = self.wants_offscreen_slice();
        }
    }

    /// Store a rendered slice texture and camera, marking the slice ready; ignored when unneeded.
    pub fn store_slice(&mut self, ctx: &egui::Context, image: egui::ColorImage, cam: SliceCam) {
        if self.current_frame.is_none() || !self.wants_offscreen_slice() {
            return;
        }
        if cam.try_plane_signature().is_none()
            || !cam.half_extent.is_finite()
            || cam.half_extent <= 0.0
        {
            return;
        }
        if let Some(texture) = self.texture.as_mut() {
            texture.set(image, egui::TextureOptions::LINEAR);
        } else {
            self.texture =
                Some(ctx.load_texture("occluview-section", image, egui::TextureOptions::LINEAR));
        }
        self.ruler.sync_plane(cam);
        self.slice_cam = Some(cam);
        self.rendered_frame = self.current_frame;
        self.slice_ready = true;
        self.needs_render = false;
    }

    /// Focus point and half-extent framing the posed slice, or `bbox` when unposed.
    pub fn focus(&self, bbox: Aabb) -> (Vec3, f32) {
        self.posed_focus().unwrap_or_else(|| {
            let center = if bbox.is_empty() {
                Vec3::ZERO
            } else {
                bbox.center()
            } + self.slice_view.pan;
            let diagonal = if bbox.is_empty() {
                1.0
            } else {
                bbox.half_diagonal().max(1.0)
            };
            (
                center,
                (diagonal / self.slice_view.zoom).max(MIN_SLICE_HALF_EXTENT_MM),
            )
        })
    }

    pub(super) fn slice_zoom(&self) -> f32 {
        self.slice_view.zoom
    }

    /// Zoom the slice at `pointer` in `viewport_rect` by wheel `notches`; reports change.
    pub fn zoom_at_cursor(
        &mut self,
        viewport_rect: egui::Rect,
        pointer: Option<egui::Pos2>,
        notches: f32,
    ) -> bool {
        let frame = self.current_frame;
        self.zoom_at_cursor_with_frame(viewport_rect, pointer, notches, |_, _| frame)
    }

    /// Anchor the cursor using the final framing after the zoom clamps.
    pub(super) fn zoom_at_cursor_with_frame(
        &mut self,
        viewport_rect: egui::Rect,
        pointer: Option<egui::Pos2>,
        notches: f32,
        frame_for_zoom: impl FnOnce(f32, f32) -> Option<SectionViewFrame>,
    ) -> bool {
        if !notches.is_finite() || notches == 0.0 {
            return false;
        }
        let (Some(pointer), Some(cam)) = (pointer, self.panel_cam()) else {
            return false;
        };
        let Some(image_rect) = crate::cut::cut_ruler::section_image_rect_for(viewport_rect) else {
            return false;
        };
        if !image_rect.contains(pointer) {
            return false;
        }
        let new_zoom = (self.slice_zoom() * SLICE_ZOOM_STEP.powf(notches))
            .clamp(SLICE_ZOOM_MIN, SLICE_ZOOM_MAX);
        if (new_zoom - self.slice_view.zoom).abs() <= f32::EPSILON {
            return false;
        }
        let Some(next_frame) = frame_for_zoom(self.slice_view.zoom, new_zoom) else {
            return false;
        };
        self.slice_view.zoom = new_zoom;
        self.sync(Some(next_frame));
        let Some(next_cam) = self.live_slice_cam() else {
            return false;
        };
        let half_ratio = next_cam.half_extent / cam.half_extent;
        let (new_focus, _) = crate::cut::cut_ruler::SlicePlaneMap::zoom_focus_at_cursor_with_basis(
            crate::cut::cut_ruler::CursorZoom {
                focus: cam.focus,
                half_extent: cam.half_extent,
                image_rect,
                cursor: pointer,
                half_ratio,
                basis: self.slice_basis,
            },
        );
        self.slice_view.pan += new_focus - next_cam.focus;
        self.mark_dirty();
        true
    }

    /// Draw the section panel for `content` and return what changed.
    pub fn show<F>(
        &mut self,
        ui: &mut egui::Ui,
        content: SectionPanelContent<'_, F>,
    ) -> SectionViewUiOutcome
    where
        F: Fn(SceneMeshId) -> egui::Color32,
    {
        let SectionPanelContent {
            viewport_rect,
            section,
            color_for,
            locale,
            unit,
        } = content;
        let mut outcome = SectionViewUiOutcome::default();
        if !self.slice_visible() {
            return outcome;
        }
        let Some(cam) = self.panel_cam() else {
            return outcome;
        };
        let previous_thickness = self.ruler.thickness_probe();
        let render = SectionRender {
            mode: self.prefs.mode,
            measure_mode: self.prefs.measure_mode,
            magnet: self.prefs.magnet,
            texture: matches!(self.prefs.mode, SectionDisplay::Mesh)
                .then_some(self.texture.as_ref())
                .flatten(),
            section,
            color_for,
        };
        let out = crate::cut::cut_ruler::show_section_panel_with_basis(
            crate::cut::cut_ruler::SectionPanelInput {
                ui,
                viewport_rect,
                cam,
                basis: self.slice_basis,
                ruler: &mut self.ruler,
                render,
                locale,
                unit,
            },
        );
        if self.apply_display_mode(out.mode) {
            outcome.viewport_needs_render = true;
        }
        self.prefs.measure_mode = out.measure_mode;
        self.prefs.magnet = out.magnet;
        if out.panned {
            self.slice_view.pan += out.pan_delta;
            self.needs_render = self.wants_offscreen_slice();
            outcome.viewport_needs_render = true;
        }
        outcome.consumed_pointer = out.consumed;
        outcome.command = out.command;
        outcome.thickness_probe = self.ruler.thickness_probe();
        outcome.thickness_changed = outcome.thickness_probe != previous_thickness;
        outcome
    }

    pub(super) fn set_thickness(&mut self, entry: Vec3, exit: Vec3, thickness_mm: f32) {
        if let Some(cam) = self.live_slice_cam() {
            self.ruler.set_thickness(entry, exit, thickness_mm, cam);
        }
    }

    pub(super) fn set_measure_mode(&mut self, mode: SliceMeasureMode) {
        self.prefs.measure_mode = mode;
    }

    /// In-plane axes of the section image.
    pub fn slice_basis(&self) -> SliceBasis {
        self.slice_basis
    }

    fn apply_display_mode(&mut self, mode: SectionDisplay) -> bool {
        if self.prefs.mode == mode {
            return false;
        }
        self.prefs.mode = mode;
        self.slice_ready = false;
        self.needs_render = matches!(mode, SectionDisplay::Mesh);
        true
    }

    #[cfg(test)]
    pub(super) fn measure_mode(&self) -> SliceMeasureMode {
        self.prefs.measure_mode
    }

    #[cfg(test)]
    pub(super) fn set_display_mode(&mut self, mode: SectionDisplay) {
        let _ = self.apply_display_mode(mode);
    }

    #[cfg(test)]
    pub(super) fn display_mode(&self) -> SectionDisplay {
        self.prefs.mode
    }

    #[cfg(test)]
    pub(super) fn set_magnet(&mut self, magnet: bool) {
        self.prefs.magnet = magnet;
    }

    #[cfg(test)]
    pub(super) fn magnet(&self) -> bool {
        self.prefs.magnet
    }

    #[cfg(test)]
    pub(super) fn texture_id(&self) -> Option<egui::TextureId> {
        self.texture.as_ref().map(egui::TextureHandle::id)
    }

    #[cfg(test)]
    pub(super) fn slice_ready(&self) -> bool {
        self.slice_ready
    }

    #[cfg(test)]
    pub(super) fn needs_render(&self) -> bool {
        self.needs_render
    }

    #[cfg(test)]
    pub(super) fn live_cam(&self) -> Option<SliceCam> {
        self.live_slice_cam()
    }

    #[cfg(test)]
    pub(super) fn ruler(&self) -> &CutRuler {
        &self.ruler
    }

    #[cfg(test)]
    pub(super) fn ruler_mut(&mut self) -> &mut CutRuler {
        &mut self.ruler
    }

    #[cfg(test)]
    pub(super) fn set_pan(&mut self, pan: Vec3) {
        self.slice_view.pan = pan;
    }

    #[cfg(test)]
    pub(super) fn pan(&self) -> Vec3 {
        self.slice_view.pan
    }

    fn panel_cam(&self) -> Option<SliceCam> {
        match self.prefs.mode {
            SectionDisplay::Mesh => self.slice_cam,
            SectionDisplay::Lines => self.live_slice_cam(),
        }
    }

    fn live_slice_cam(&self) -> Option<SliceCam> {
        let frame = self.current_frame?;
        let (focus, half_extent) = self.posed_focus()?;
        Some(SliceCam {
            focus,
            normal: frame.normal(),
            half_extent,
        })
    }

    fn posed_focus(&self) -> Option<(Vec3, f32)> {
        let pose = self.current_frame?.pose();
        let half = (pose.radius_mm * SLICE_FRAME_RADIUS_MULTIPLE).max(1.0);
        let pan = if self.slice_view.pan.is_finite() {
            self.slice_view.pan
        } else {
            Vec3::ZERO
        };
        let center = pose.center + pan;
        let half_extent = (half / self.slice_view.zoom).max(MIN_SLICE_HALF_EXTENT_MM);
        if !center.is_finite() || !half_extent.is_finite() {
            return None;
        }
        Some((center, half_extent))
    }
}

/// Whether the plane center or facing changed; the disc radius is ignored.
fn plane_moved(lhs: Option<SectionViewFrame>, rhs: Option<SectionViewFrame>) -> bool {
    /// Position tolerance for treating two slice frames as the same, in millimeters.
    const POS_EPS: f32 = 1.0e-4;

    /// Normal tolerance for treating two slice frames as the same.
    const NORMAL_EPS: f32 = 1.0e-5;
    match (lhs, rhs) {
        (Some(lhs), Some(rhs)) => {
            lhs.pose().center.distance_squared(rhs.pose().center) > POS_EPS * POS_EPS
                || lhs.pose().plane_normal.dot(rhs.pose().plane_normal) < 1.0 - NORMAL_EPS
                || lhs.normal().dot(rhs.normal()) < 1.0 - NORMAL_EPS
        }
        (None, None) => false,
        _ => true,
    }
}

fn frames_moved(lhs: Option<SectionViewFrame>, rhs: Option<SectionViewFrame>) -> bool {
    match (lhs, rhs) {
        (Some(lhs), Some(rhs)) => {
            pose_moved(&lhs.pose(), &rhs.pose())
                || lhs.normal().dot(rhs.normal()) < 1.0 - FRAME_NORMAL_EPS
        }
        (None, None) => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests;
