//! Shared UI modules: theme and visuals, icons, modal surface, hints, scale
//! bar, and accessibility. `live_viewport` and the public `invalidation`
//! module stay at the crate root: they are viewport state, not shared UI.

pub(crate) mod accessibility;
pub(crate) mod app_chrome;
pub(crate) mod icons;
pub(crate) mod interaction_hints;
pub(crate) mod modal_surface;
pub(crate) mod scale_bar;
pub(crate) mod status_row;
pub(crate) mod toolbar_toggle;
pub(crate) mod ui_theme;
