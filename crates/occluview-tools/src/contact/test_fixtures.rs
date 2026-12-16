//! Shared contact-test fixtures for building small scenes, requests and fields.

#![allow(
    clippy::expect_used,
    reason = "shared contact fixtures build expected scenes"
)]

use std::sync::Arc;

use glam::Vec3;
use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId, Vertex};
use occluview_render::ContactFieldTexels;

use super::state::{ContactLayerField, ContactPair, ContactRequest};
use super::worker::ContactJobKeys;

/// A small triangle in a plane, at `z`, offset in x.
pub(super) fn slab(z: f32, x: f32) -> Mesh {
    Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(x, 0.0, z)),
            Vertex::at(Vec3::new(x + 1.0, 0.0, z)),
            Vertex::at(Vec3::new(x, 1.0, z)),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh")
}

pub(super) fn request(request_id: u64, keys: ContactJobKeys, pair: ContactPair) -> ContactRequest {
    ContactRequest {
        request_id,
        keys,
        pair,
    }
}

pub(super) fn field(layer: SceneMeshId, value: f32) -> ContactLayerField {
    ContactLayerField {
        layer,
        signed_mm: Arc::new(vec![value; 3]),
        texels: Arc::new(ContactFieldTexels::new(vec![0, 0, 0, 0], 1, 1).expect("a 1x1 field")),
        revision: 1,
    }
}

pub(super) fn scene_of(meshes: Vec<Mesh>) -> Scene {
    let mut scene = Scene::new();
    for mesh in meshes {
        scene.add(SceneMesh::new(mesh));
    }
    scene
}
