//! State for the Align Scans tool: click model, worker, settings, overlay and drag.
//!
//! The methods live in `impl OccluViewApp` blocks under `app/align/` and access the
//! fields through `self.align.<field>`.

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
    /// The Best fit result the pair sits in. Only this authorizes a heatmap: a
    /// map describes one fitted pose of one pair of surfaces.
    pub(crate) fitted: Option<FittedAlignment>,
    /// What the job in flight was computed from, captured at submission. A
    /// result that lands on anything else is dropped instead of applied.
    pub(crate) pending_fit: Option<FitKey>,
    /// Indices of clicked pairs the last fit dropped as outliers, ascending.
    pub(crate) rejected: Vec<u32>,
    /// Per-layer overlay colours currently on screen.
    pub(crate) overlay_colors: Vec<(SceneMeshId, Arc<Vec<[u8; 4]>>)>,
    /// The flat arrays the align worker takes, kept between jobs so a settings
    /// change does not re-copy geometry that has not moved.
    pub(crate) geometry: AlignGeometry,
    /// The vertex buffer a deviation map is uploaded through, repainted across
    /// re-colours instead of rebuilt.
    pub(crate) painted: PaintedVertexCache,
    /// Set when new colours are attached and the GPU has not seen them yet.
    /// Consumed by the viewport sync, which knows whether a prepared scene exists.
    pub(crate) deviation_push_pending: bool,
    /// What the operator marked out of the match, on both scans. Owns its revision
    /// and coverage counts, so no mask change escapes the caches downstream.
    pub(crate) markings: Markings,
    pub(crate) drag: Option<AlignDrag>,
    /// Last primary-pointer location in an open manual drag. egui may deliver
    /// the release in the same frame as the move.
    pub(crate) drag_last_pointer_pos: Option<egui::Pos2>,
    /// Modifiers last seen while the primary drag was open. egui reports only the
    /// final modifiers for a whole `RawInput` batch, so event replay needs this.
    pub(crate) drag_modifiers: Option<egui::Modifiers>,
    /// Set only after a pointer segment changes the live pose. A click on the
    /// surface alone must not revoke an otherwise valid alignment result.
    pub(crate) drag_pose_changed: bool,
    pub(crate) constraint: DragConstraint,
    pub(crate) brush: AlignBrush,
    /// What the per-vertex colours on the moving scan currently mean.
    pub(crate) overlay: AlignOverlay,
    pub(crate) session_poses: Vec<(SceneMeshId, Affine3A)>,
    pub(crate) tab: AlignTab,
    /// Layers faded while the map is up. Applied when uniforms are built, never
    /// written into the scene, so history and saves never see the fade.
    pub(crate) ghosted: Vec<SceneMeshId>,
}

/// The scene and the matching settings one fit was computed from. Compared
/// whole, never hashed: equal keys mean the fit still describes what is on
/// screen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FitKey {
    pub(crate) content_revision: u64,
    pub(crate) roles: [SceneMeshId; 2],
    pub(crate) geometry: [u64; 2],
    pub(crate) transforms: [Affine3A; 2],
    /// Whether each layer was visible when the fit was computed.
    pub(crate) visible: [bool; 2],
    pub(crate) mask_revision: u64,
    pub(crate) influence_radius: u64,
    pub(crate) orientation: occluview_align::Orientation,
}

/// A landed Best fit: the state it left the pair in, and how sure the geometry
/// is of it. Applying a fit never raises its confidence.
pub(crate) struct FittedAlignment {
    pub(crate) key: FitKey,
    pub(crate) confidence: occluview_align::Confidence,
}
