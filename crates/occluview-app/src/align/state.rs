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

/// The overlay drawn on the live scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AlignOverlay {
    #[default]
    Nothing,
    Map,
    Marks,
}

/// An open hand drag.
#[derive(Clone, Copy)]
pub(crate) struct AlignDrag {
    pub(crate) layer: SceneMeshId,
    /// Pose when the gesture began, so the whole drag is one undo step.
    pub(crate) start: Affine3A,
    /// Grabbed surface point in the layer's local frame.
    pub(crate) grab_local: Vec3,
}

/// Align Scans session state for one scene.
#[derive(Default)]
pub(crate) struct AlignState {
    pub(crate) tool: AlignTool,
    pub(crate) worker: Option<AlignWorker>,
    pub(crate) settings: AlignSettings,
    pub(crate) status: Option<String>,

    /// Best-fit result the pair sits in; only this authorizes a heatmap.
    pub(crate) fitted: Option<FittedAlignment>,
    /// What the job in flight was computed from; mismatched results are dropped.
    pub(crate) pending_fit: Option<FitKey>,
    pub(crate) rejected: Vec<u32>,

    pub(crate) overlay_colors: Vec<(SceneMeshId, Arc<Vec<[u8; 4]>>)>,
    pub(crate) geometry: AlignGeometry,
    pub(crate) painted: PaintedVertexCache,
    pub(crate) overlay_push_pending: bool,

    pub(crate) markings: Markings,
    pub(crate) drag: Option<AlignDrag>,
    pub(crate) drag_last_pointer_pos: Option<egui::Pos2>,
    pub(crate) drag_modifiers: Option<egui::Modifiers>,
    pub(crate) drag_pose_changed: bool,
    pub(crate) constraint: DragConstraint,
    pub(crate) brush: AlignBrush,
    pub(crate) overlay: AlignOverlay,

    /// Poses, one per layer, so the session reverts as one step.
    pub(crate) session_poses: Vec<(SceneMeshId, Affine3A)>,

    pub(crate) tab: AlignTab,
    /// Layers faded while the map is up; never written into the scene.
    pub(crate) ghosted: Vec<SceneMeshId>,
}

/// Scene inputs a fit and the map it authorizes depend on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FitKey {
    pub(crate) content_revision: u64,
    pub(crate) roles: [SceneMeshId; 2],
    pub(crate) geometry: [u64; 2],
    pub(crate) transforms: [Affine3A; 2],
    pub(crate) visible: [bool; 2],
    pub(crate) mask_revision: u64,
    pub(crate) influence_radius_bits: u64,
    /// Normal policy and measured-deviation sign convention.
    pub(crate) orientation: occluview_align::Orientation,
}

/// A landed fit and the key it was computed from.
pub(crate) struct FittedAlignment {
    pub(crate) key: FitKey,
    pub(crate) confidence: occluview_align::Confidence,
}
