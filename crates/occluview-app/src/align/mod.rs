//! Registration of one scan onto another: point pairs, mark-out brush, drag
//! constraints, background fit, deviation overlay, and per-scene state.

pub(crate) mod brush;
pub(crate) mod drag;
pub(crate) mod geometry_cache;
pub(crate) mod markings;
pub(crate) mod overlay;
pub(crate) mod panel;
pub(crate) mod settings;
pub(crate) mod state;
pub(crate) mod tool;
pub(crate) mod worker;

pub(crate) use brush as align_brush;
pub(crate) use drag as align_drag;
pub(crate) use geometry_cache as align_geometry;
pub(crate) use markings as align_markings;
pub(crate) use overlay as align_overlay;
pub(crate) use panel as align_panel;
pub(crate) use panel::brush as align_panel_brush;
pub(crate) use panel::map as align_panel_map;
pub(crate) use panel::roles as align_panel_roles;
pub(crate) use panel::settings as align_panel_settings;
pub(crate) use state as align_state;
pub(crate) use tool as align_tool;
pub(crate) use worker as align_worker;
