//! Mesh editor tool window: the window shell (`overlay`), the section controls
//! and commit bar it declares (`overlay::sections`, `overlay::session`), and the
//! editor's icon set (`icons`).

pub(crate) mod icons;
pub(crate) mod overlay;
mod settings;

// Compatibility aliases so callers can keep the `mesh_editor_*` module names.
pub(crate) use icons as mesh_editor_icons;
pub(crate) use overlay as mesh_editor_overlay;
