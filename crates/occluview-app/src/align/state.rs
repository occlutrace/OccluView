//! Per-scene state for Align Scans: tool, worker, settings, fit bookkeeping, caches,
//! markings, overlay and drag.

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

/// The overlay drawn on the live scene: a measured map, brush marks, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AlignOverlay {
    #[default]
    /// No overlay is drawn.
    Nothing,
    /// Measured deviation colors are drawn.
    Map,
    /// Brush mark colors are drawn.
    Marks,
}

/// An open hand drag: the layer, its start pose, and the grabbed surface point.
#[derive(Clone, Copy)]
pub(crate) struct AlignDrag {
    /// The layer the gesture moves.
    pub(crate) layer: SceneMeshId,
    /// Its pose when the gesture began, so the whole drag is one undo step.
    pub(crate) start: Affine3A,
    /// The grabbed surface point in the layer's local frame; Ctrl steps map it through the live pose.
    pub(crate) grab_local: Vec3,
}

/// Align Scans session state for one scene.
#[derive(Default)]
pub(crate) struct AlignState {
    pub(crate) tool: AlignTool,
    pub(crate) worker: Option<AlignWorker>,
    pub(crate) settings: AlignSettings,
    /// Localized status line for the panel.
    pub(crate) status: Option<String>,

    /// The Best fit result the pair sits in; only this authorizes a heatmap.
    pub(crate) fitted: Option<FittedAlignment>,
    /// What the job in flight was computed from; a mismatched result is dropped.
    pub(crate) pending_fit: Option<FitKey>,
    /// Zero-based indices of the point pairs the last fit rejected; cleared when the fit is forgotten.
    pub(crate) rejected: Vec<u32>,

    /// Overlay colors per layer, retained so a renderer rebuild can re-upload them.
    pub(crate) overlay_colors: Vec<(SceneMeshId, Arc<Vec<[u8; 4]>>)>,
    pub(crate) geometry: AlignGeometry,
    pub(crate) painted: PaintedVertexCache,
    /// An overlay upload is owed to the renderer.
    pub(crate) deviation_push_pending: bool,

    /// What the operator marked out of the match, with its revision and coverage counts.
    pub(crate) markings: Markings,
    pub(crate) drag: Option<AlignDrag>,
    pub(crate) drag_last_pointer_pos: Option<egui::Pos2>,
    pub(crate) drag_modifiers: Option<egui::Modifiers>,
    pub(crate) drag_pose_changed: bool,
    pub(crate) constraint: DragConstraint,
    pub(crate) brush: AlignBrush,
    pub(crate) overlay: AlignOverlay,

    /// Poses, one per layer, so the session can be reverted as one step.
    pub(crate) session_poses: Vec<(SceneMeshId, Affine3A)>,

    pub(crate) tab: AlignTab,
    /// Layers faded while the map is up; never written into the scene.
    pub(crate) ghosted: Vec<SceneMeshId>,
}

/// Scene inputs a fit and the map it authorizes depend on; a result is applied
/// only while they still match.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FitKey {
    /// Document content revision.
    pub(crate) content_revision: u64,
    /// Moving and fixed layer, in that order.
    pub(crate) roles: [SceneMeshId; 2],
    /// Moving and fixed mesh geometry ids.
    pub(crate) geometry: [u64; 2],
    /// Moving and fixed world poses.
    pub(crate) transforms: [Affine3A; 2],
    /// Moving and fixed visibility.
    pub(crate) visible: [bool; 2],
    /// Markings revision that shaped the masks.
    pub(crate) mask_revision: u64,
    /// The influence radius in raw f64 bits, so the key compares exactly.
    pub(crate) influence_radius_bits: u64,
    /// Normal policy for the fit and sign convention for the measured deviation.
    pub(crate) orientation: occluview_align::Orientation,
}

/// A landed fit and the key it was computed from.
pub(crate) struct FittedAlignment {
    pub(crate) key: FitKey,
    /// Confidence of the candidate that was applied.
    pub(crate) confidence: occluview_align::Confidence,
}
