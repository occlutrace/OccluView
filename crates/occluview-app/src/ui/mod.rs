//! Shared UI modules re-exported from `occluview-ui`; app-only window chrome stays here.

pub(crate) mod app_chrome;

pub(crate) use occluview_ui::ui::{
    accessibility, chip, format, icons, interaction_hints, modal_surface, palette, scale_bar,
    status_row, text_fit, theme, toolbar_toggle,
};
