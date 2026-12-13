//! Workspace identity, layout, input ownership, and user commands.
//! A core `Scene` owns case contents; this module does not.

pub(crate) mod commands;
mod drop;
pub(crate) mod history;
pub(crate) mod id;
pub(crate) mod input;
mod layer_drag;
pub(crate) mod layout;
pub(crate) mod loading;
mod model;
mod pane;
mod pane_geometry;
mod pointer;
mod show;
mod session;
pub(in crate::app) mod state;
#[cfg(test)]
mod tests;
mod transfer;
