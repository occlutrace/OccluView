//! Render app modules: bounds, contact, device, live, offscreen, scene, and uniform support.

mod bounds;

mod contact;

mod device;

mod live;

mod offscreen;

mod scene;

mod uniform;

pub(in crate::app) use contact::scene_mesh_uniform_with_contact;

#[cfg(test)]
mod offscreen_tests;
