//! Cutting the scene open and probing the section.
//! Child modules hold the gesture, geometry, overlay, ruler, view, and probe.

pub(crate) mod cut_geometry;

pub(crate) mod cut_manipulator;

#[cfg(test)]
mod cut_manipulator_hostile_tests;

pub(crate) mod cut_overlay;

pub(crate) mod cut_ruler;

pub(crate) mod cut_tool;

pub(crate) mod probe_section;

pub(crate) mod section_view;
