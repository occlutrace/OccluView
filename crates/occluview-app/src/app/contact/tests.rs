//! Contact readings at application level: worker answers, scene sync, the
//! Escape order, and popover wiring.

#![allow(
    clippy::expect_used,
    clippy::float_cmp,
    reason = "test bodies unwrap fixtures and compare exact millimeter values"
)]

use std::time::Duration;

use glam::Vec3;
use occluview_contact::{ContactDiagnostics, ContactStats};
use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId, Vertex};

use crate::app::OccluViewApp;
use crate::contact::state::ContactRequest;
use crate::contact::worker::{ContactCompletion, ContactFailure, ContactOutcome};

mod answers;
mod escape;
mod hover;
mod layout;
mod probe;
mod reading;
mod readout;

pub(super) fn triangle(x: f32, z: f32) -> Mesh {
    Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(x, 0.0, z)),
            Vertex::at(Vec3::new(x + 1.0, 0.0, z)),
            Vertex::at(Vec3::new(x, 1.0, z)),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle is a mesh")
}

fn three_layer_scene() -> (Scene, SceneMeshId, SceneMeshId, SceneMeshId) {
    let mut scene = Scene::new();
    let first = scene.add(SceneMesh::new(triangle(0.0, 0.0)));
    let second = scene.add(SceneMesh::new(triangle(0.0, 0.1)));
    let third = scene.add(SceneMesh::new(triangle(0.0, 5.0)));
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    (scene, ids[first], ids[second], ids[third])
}

pub(super) fn open_contacts_on(app: &mut OccluViewApp, layer: SceneMeshId) -> bool {
    app.workspace.scenes[0].tools.align.settings.show_deviation = false;
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    app.active_context()
        .expect("live test scene")
        .begin_contacts_from_layer(&scene, layer)
}

fn pending(app: &OccluViewApp) -> ContactRequest {
    app.workspace.scenes[0]
        .tools
        .contacts
        .pending_request()
        .expect("a submitted reading waits for its answer")
}

fn wait_for_contact_worker(app: &OccluViewApp, timeout: Duration) -> bool {
    app.workspace.scenes[0]
        .tools
        .contacts
        .worker()
        .is_some_and(|worker| worker.wait_for_output(timeout))
}

fn deliver_answer(app: &OccluViewApp, request: ContactRequest, failure: ContactFailure) {
    let worker = app.workspace.scenes[0]
        .tools
        .contacts
        .worker()
        .expect("a worker");
    worker.publish_for_tests(ContactCompletion {
        generation: worker.generation(),
        request_id: request.request_id,
        keys: request.keys,
        outcome: ContactOutcome::Failed(failure),
    });
}

fn deliver_measured_answer(app: &OccluViewApp, request: ContactRequest) {
    let worker = app.workspace.scenes[0]
        .tools
        .contacts
        .worker()
        .expect("a worker");
    worker.publish_for_tests(ContactCompletion {
        generation: worker.generation(),
        request_id: request.request_id,
        keys: request.keys,
        outcome: ContactOutcome::Measured {
            subject_signed_mm: vec![-0.05; 3],
            antagonist_signed_mm: vec![0.05; 3],
            stats: ContactStats::default(),
            diagnostics: ContactDiagnostics {
                subject_verts: 3,
                antagonist_verts: 3,
                subject_measured: 3,
                antagonist_measured: 3,
                ..ContactDiagnostics::default()
            },
        },
    });
}
