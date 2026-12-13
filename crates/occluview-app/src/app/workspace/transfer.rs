//! Atomic layer moves between scenes, linked to workspace history.
//! Applying clones `SceneMesh` entries that share the original `Arc<Mesh>`; no buffers are copied.

mod apply;
mod command;
mod navigate;
mod record;
#[cfg(test)]
mod tests;
