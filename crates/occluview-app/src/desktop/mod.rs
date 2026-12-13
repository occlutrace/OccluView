//! Desktop integration: shell surfaces, recent files, per-user state paths,
//! single-instance handoff, and the update notice. `startup` and `app_bootstrap`
//! stay at the crate root: they are the composition root.

pub(crate) mod app_paths;
#[cfg(windows)]
pub(crate) mod jump_list;
pub(crate) mod jump_list_model;
pub(crate) mod recent_files;
#[cfg(windows)]
pub(crate) mod shell_refresh;
pub(crate) mod single_instance;
pub(crate) mod system_info;
pub(crate) mod update_notice;
