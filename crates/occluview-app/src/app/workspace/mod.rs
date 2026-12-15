//! Workspace identity, layout, input ownership, and user commands.
//! A core `Scene` owns case contents; this module does not.

pub(in crate::app) mod commands;

mod drop;

pub(crate) mod history;

pub(crate) mod id;

pub(in crate::app) mod input;

mod layer_drag;

pub(in crate::app) mod layout;

pub(crate) mod loading;

mod pane;

mod pane_geometry;

mod pointer;

mod session;

mod show;

pub(in crate::app) mod state;

#[cfg(test)]
mod tests;

mod transfer;
