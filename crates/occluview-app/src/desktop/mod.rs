//! Desktop integration: shell surfaces, recent files, state paths, graphics
//! info, single instance and updates. Startup stays at the crate root.

pub(crate) mod app_paths;

pub(crate) mod graphics_info;

#[cfg(windows)]
pub(crate) mod jump_list;

#[cfg(any(windows, test))]
mod jump_list_model;

pub(crate) mod recent_files;

#[cfg(windows)]
pub(crate) mod shell_refresh;

pub(crate) mod single_instance;

pub(crate) mod update_notice;
