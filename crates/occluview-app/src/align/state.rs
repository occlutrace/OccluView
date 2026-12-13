//! State for the Align Scans tool: click model, worker, settings, overlay and drag.
//! Methods live in `impl OccluViewApp` blocks under `app/align/`.

use crate::align::align_brush::AlignBrush;
use crate::align::align_drag::DragConstraint;
use crate::align::align_geometry::{AlignGeometry, PaintedVertexCache};
use crate::align::align_markings::Markings;
use crate::align::align_panel::AlignTab;
use crate::align::align_tool::AlignTool;
use crate::align::align_worker::{AlignSettings, AlignWorker};
use crate::app::align::display::AlignOverlay;
use crate::app::align::drag::AlignDrag;
use glam::Affine3A;
use occluview_align::DeviationStats;
use occluview_core::SceneMeshId;
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct AlignState {
    pub(crate) tool: AlignTool,
    pub(crate) worker: Option<AlignWorker>,
    pub(crate) settings: AlignSettings,
    pub(crate) status: Option<String>,
    pub(crate) deviation_stats: Option<DeviationStats>,
    /// The Best fit result the pair sits in; only this authorizes a heatmap.
    pub(crate) fitted: Option<FittedAlignment>,
    /// What the job in flight was computed from; a mismatched result is dropped.
    pub(crate) pending_fit: Option<FitKey>,
    pub(crate) rejected: Vec<u32>,
    pub(crate) overlay_colors: Vec<(SceneMeshId, Arc<Vec<[u8; 4]>>)>,
    /// Flat arrays the align worker takes, kept across jobs.
    pub(crate) geometry: AlignGeometry,
    /// Vertex buffer that deviation maps are uploaded through.
    pub(crate) painted: PaintedVertexCache,
    /// New colours attached but not yet sent to the GPU.
    pub(crate) deviation_push_pending: bool,
    /// What the operator marked out of the match, with its revision and coverage counts.
    pub(crate) markings: Markings,
    pub(crate) drag: Option<AlignDrag>,
    pub(crate) drag_last_pointer_pos: Option<egui::Pos2>,
    pub(crate) drag_modifiers: Option<egui::Modifiers>,
    /// Set only after a pointer segment changes the live pose.
    pub(crate) drag_pose_changed: bool,
    pub(crate) constraint: DragConstraint,
    pub(crate) brush: AlignBrush,
    pub(crate) overlay: AlignOverlay,
    pub(crate) session_poses: Vec<(SceneMeshId, Affine3A)>,
    pub(crate) tab: AlignTab,
    /// Layers faded while the map is up; never written into the scene.
    pub(crate) ghosted: Vec<SceneMeshId>,
}

/// The scene and matching settings one fit was computed from. Compared whole.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FitKey {
    pub(crate) content_revision: u64,
    pub(crate) roles: [SceneMeshId; 2],
    pub(crate) geometry: [u64; 2],
    pub(crate) transforms: [Affine3A; 2],
    pub(crate) visible: [bool; 2],
    pub(crate) mask_revision: u64,
    pub(crate) influence_radius: u64,
    pub(crate) orientation: occluview_align::Orientation,
}

/// A landed Best fit: its key and confidence.
pub(crate) struct FittedAlignment {
    pub(crate) key: FitKey,
    pub(crate) confidence: occluview_align::Confidence,
}
