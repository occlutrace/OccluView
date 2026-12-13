//! Mesh editor tool window: the overlay shell, its section controls and the
//! editor icons.

pub(crate) mod icons;
pub(crate) mod overlay;
mod settings;

// Compatibility aliases so callers can keep the `mesh_editor_*` module names.
pub(crate) use icons as mesh_editor_icons;
pub(crate) use overlay as mesh_editor_overlay;
