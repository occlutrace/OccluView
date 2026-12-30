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
    /// Draw no alignment overlay.
    #[default]
    Nothing,
    /// Draw the deviation heatmap.
    Map,
    /// Draw exclusion marks.
    Marks,
}

/// An open hand drag.
#[derive(Clone, Copy)]
pub struct AlignDrag {
    /// Layer being dragged.
    pub layer: SceneMeshId,
    /// Pose when the gesture began, so the whole drag is one undo step.
    pub start: Affine3A,
    /// Grabbed surface point in the layer's local frame.
    pub grab_local: Vec3,
}

/// Align Scans session state for one scene.
#[derive(Default)]
pub struct AlignState {
    /// Point-pair selection state.
    pub tool: AlignTool,
    /// Background align worker, when started.
    pub worker: Option<AlignWorker>,
    /// Alignment settings for the session.
    pub settings: AlignSettings,
    /// Status line shown in the panel.
    pub status: Option<String>,

    /// Best-fit result the pair sits in; only this authorizes a heatmap.
    pub fitted: Option<FittedAlignment>,
    /// Pair count of the point fit the scans sit on; Best fit is then the next step.
    pub seated_pairs: Option<usize>,
    /// What the job in flight was computed from; mismatched results are dropped.
    pub pending_fit: Option<FitKey>,
    /// Zero-based indices of pairs the last fit rejected.
    pub rejected: Vec<u32>,

    /// Per-layer vertex colors pushed to the live overlay.
    pub overlay_colors: Vec<(SceneMeshId, Arc<Vec<[u8; RGBA_CHANNELS]>>)>,
    /// Cached positions and indices for the session.
    pub geometry: AlignGeometry,
    /// Painted vertex copies that carry the mark overlay.
    pub painted: PaintedVertexCache,
    /// Whether the painted overlay still needs pushing to the scene.
    pub overlay_push_pending: bool,

    /// Exclusion masks for both scans.
    pub markings: Markings,
    /// Open hand drag, if any.
    pub drag: Option<AlignDrag>,
    /// Pointer position from the previous drag frame.
    pub drag_last_pointer_pos: Option<egui::Pos2>,
    /// Modifier keys held during the drag.
    pub drag_modifiers: Option<egui::Modifiers>,
    /// Whether the current drag has changed a pose.
    pub drag_pose_changed: bool,
    /// Constraint applied to hand drags.
    pub constraint: DragConstraint,
    /// Exclusion brush settings.
    pub brush: AlignBrush,
    /// Overlay currently drawn on the live scene.
    pub overlay: AlignOverlay,

    /// Poses, one per layer, so the session reverts as one step.
    pub session_poses: Vec<(SceneMeshId, Affine3A)>,

    /// Selected Align window tab.
    pub tab: AlignTab,
    /// Layers faded while the map is up; never written into the scene.
    pub ghosted: Vec<SceneMeshId>,
}

/// Scene inputs a fit and the map it authorizes depend on.
#[derive(Clone, Debug, PartialEq)]
pub struct FitKey {
    /// Scene content revision the fit was computed from.
    pub content_revision: u64,
    /// Layer ids of the moving and fixed scans.
    pub roles: [SceneMeshId; 2],
    /// Geometry ids of the two meshes.
    pub geometry: [u64; 2],
    /// Authored transforms of the two meshes.
    pub transforms: [Affine3A; 2],
    /// Visibility flags of the two scans.
    pub visible: [bool; 2],
    /// Markings revision the fit used.
    pub mask_revision: u64,
    /// Influence radius as raw bits for exact comparison.
    pub influence_radius_bits: u64,
    /// Normal policy and measured-deviation sign convention.
    pub orientation: occluview_align::Orientation,
}

/// A landed fit and the key it was computed from.
pub struct FittedAlignment {
    /// Inputs the fit was computed from.
    pub key: FitKey,
    /// Confidence of the fitted pose.
    pub confidence: occluview_align::Confidence,
}
