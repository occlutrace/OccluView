//! Atomic layer moves between scenes, linked to workspace history.
//!
//! The payload stores layer ids and metadata. Applying a transfer clones
//! `SceneMesh` entries that share the original `Arc<Mesh>`, so no vertex or
//! texture buffers are copied.

mod apply;
mod command;
mod navigate;
mod record;
#[cfg(test)]
mod tests;
