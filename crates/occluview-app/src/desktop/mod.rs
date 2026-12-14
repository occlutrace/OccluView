//! Desktop integration: shell surfaces, recent files, state paths, single instance, updates; startup stays at the crate root.

pub(crate) mod app_paths;
#[cfg(windows)]
pub(crate) mod jump_list;
#[cfg(any(windows, test))]
pub(crate) mod jump_list_model;
pub(crate) mod recent_files;
#[cfg(windows)]
pub(crate) mod shell_refresh;
pub(crate) mod single_instance;
pub(crate) mod system_info;
pub(crate) mod update_notice;
