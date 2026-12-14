//! Layer moves between two scenes as one workspace history step.
//! Applying clones `SceneMesh` entries that share the original `Arc<Mesh>`; geometry buffers
//! are not copied.

mod apply;
mod command;
mod navigate;
mod record;
mod resync;
#[cfg(test)]
mod tests;
