//! Shared Align test fixtures: layer pairs, landed fits, search results, and snapshots.

use std::sync::Arc;

use eframe::egui;
use glam::{Affine3A, DAffine3};

use occluview_align::{
    AlignmentInput, AlignmentSearchResult, Completion, Confidence, MeshInput,
    RefinementTermination, Rigid, SearchControl, SearchSettings, Soup, search_alignment,
};
use occluview_core::{Scene, SceneMeshId};

use crate::align::state::FittedAlignment;
use crate::align::worker::AlignOutcome;
use crate::app::OccluViewApp;
use crate::app::SceneContext;
use crate::app::test_support::{named_scene, push_named_layer, test_app};

pub(super) fn app_with_a_pair(name: &str) -> (OccluViewApp, SceneMeshId, SceneMeshId) {
    let mut app = test_app(name);
    let mut scene = named_scene("lower", 0.0);
    let fixed_id = scene.meshes()[0].id();
    let moving_id = push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[moving_id, fixed_id]);
    (app, moving_id, fixed_id)
}

/// A live scene with an armed tool, implied pair, `Weak` fit and heatmap on; no pose applied.
pub(super) fn app_with_a_landed_fit(name: &str) -> (OccluViewApp, SceneMeshId, SceneMeshId) {
    let (mut app, moving_id, fixed_id) = app_with_a_pair(name);
    app.active_context()
        .expect("live test scene")
        .mark_fitted_for_tests();
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    app.active_context()
        .expect("live test scene")
        .align_worker_mut();
    (app, moving_id, fixed_id)
}

/// A completed search result whose first candidate carries `pose` and finished seating;
/// confidence and evidence stay from the empty-mesh search.
pub(in crate::app::align) fn candidate_result(pose: Rigid) -> AlignmentSearchResult {
    let soup = Soup {
        positions: &[],
        indices: &[],
        mask: None,
    };
    let mesh = MeshInput {
        soup,
        world_from_local: DAffine3::IDENTITY,
        revision: 1,
    };
    let input = AlignmentInput {
        moving: mesh,
        fixed: mesh,
        landmarks: &[],
        seeds: &[],
    };
    let mut result = search_alignment(
        &input,
        &SearchSettings::default(),
        &SearchControl::default(),
    )
    .unwrap();
    result.completion = Completion::Complete;
    result.candidates[0].pose = pose;
    result.candidates[0].refinement = RefinementTermination::StepSmall;
    result
}

impl SceneContext<'_> {
    pub(in crate::app::align) fn land_fit_for_tests(&mut self, outcome: AlignOutcome) {
        self.tools.align.pending_fit = self.current_fit_key();
        let worker = self.align_worker_mut();
        worker.publish_for_tests(worker.generation(), outcome);
        self.drain_align_worker(&egui::Context::default());
    }

    pub(in crate::app) fn mark_fitted_for_tests(&mut self) {
        self.tools.align.fitted = self.current_fit_key().map(|key| FittedAlignment {
            key,
            confidence: Confidence::Weak,
        });
    }
}

pub(super) fn layer_pose(app: &OccluViewApp, layer: SceneMeshId) -> Affine3A {
    app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .unwrap()
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .unwrap()
        .transform
}

pub(super) fn scene_snapshot(app: &OccluViewApp) -> Scene {
    app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("live scene")
        .as_ref()
        .clone()
}
