//! Per-scene state for Align Scans.

use std::sync::Arc;

use glam::{Affine3A, Vec3};

use occluview_core::SceneMeshId;

use crate::align::brush::AlignBrush;
use crate::align::drag::DragConstraint;
use crate::align::geometry_cache::{AlignGeometry, PaintedVertexCache};
use crate::align::markings::Markings;
use crate::align::panel::AlignTab;
use crate::align::settings::AlignSettings;
use crate::align::tool::AlignTool;
use crate::align::worker::AlignWorker;
use crate::ui::palette::RGBA_CHANNELS;

/// The overlay drawn on the live scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlignOverlay {
    #[default]
    Nothing,
    Map,
    Marks,
}

/// An open hand drag.
#[derive(Clone, Copy)]
pub struct AlignDrag {
    pub layer: SceneMeshId,
    /// Pose when the gesture began, so the whole drag is one undo step.
    pub start: Affine3A,
    /// Grabbed surface point in the layer's local frame.
    pub grab_local: Vec3,
}

/// Align Scans session state for one scene.
#[derive(Default)]
pub struct AlignState {
    pub tool: AlignTool,
    pub worker: Option<AlignWorker>,
    pub settings: AlignSettings,
    pub status: Option<String>,

    /// Best-fit result the pair sits in; only this authorizes a heatmap.
    pub fitted: Option<FittedAlignment>,
    /// What the job in flight was computed from; mismatched results are dropped.
    pub pending_fit: Option<FitKey>,
    pub rejected: Vec<u32>,

    pub overlay_colors: Vec<(SceneMeshId, Arc<Vec<[u8; RGBA_CHANNELS]>>)>,
    pub geometry: AlignGeometry,
    pub painted: PaintedVertexCache,
    pub overlay_push_pending: bool,

    pub markings: Markings,
    pub drag: Option<AlignDrag>,
    pub drag_last_pointer_pos: Option<egui::Pos2>,
    pub drag_modifiers: Option<egui::Modifiers>,
    pub drag_pose_changed: bool,
    pub constraint: DragConstraint,
    pub brush: AlignBrush,
    pub overlay: AlignOverlay,

    /// Poses, one per layer, so the session reverts as one step.
    pub session_poses: Vec<(SceneMeshId, Affine3A)>,

    pub tab: AlignTab,
    /// Layers faded while the map is up; never written into the scene.
    pub ghosted: Vec<SceneMeshId>,
}

/// Scene inputs a fit and the map it authorizes depend on.
#[derive(Clone, Debug, PartialEq)]
pub struct FitKey {
    pub content_revision: u64,
    pub roles: [SceneMeshId; 2],
    pub geometry: [u64; 2],
    pub transforms: [Affine3A; 2],
    pub visible: [bool; 2],
    pub mask_revision: u64,
    pub influence_radius_bits: u64,
    /// Normal policy and measured-deviation sign convention.
    pub orientation: occluview_align::Orientation,
}

/// A landed fit and the key it was computed from.
pub struct FittedAlignment {
    pub key: FitKey,
    pub confidence: occluview_align::Confidence,
}
