//! Slicing the scene open and probing the section.
//!
//! [`cut_manipulator`] is the cut-disc gesture state machine, [`cut_geometry`]
//! its pure math, [`cut_overlay`] its painting, and [`cut_tool`] the viewport
//! adapter. [`section_view`] and [`cut_ruler`] draw the section;
//! [`probe_section`] bridges the wall-thickness probe to that view.

pub(crate) mod cut_geometry;
pub(crate) mod cut_manipulator;
#[cfg(test)]
mod cut_manipulator_hostile_tests;
pub(crate) mod cut_overlay;
pub(crate) mod cut_ruler;
pub(crate) mod cut_tool;
pub(crate) mod probe_section;
pub(crate) mod section_view;
